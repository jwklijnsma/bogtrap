<?php
/** The parts of the page that are the same in both panels. Everything from outside is escaped here. */
class Modules_Bogtrap_Page
{
    const TRAPS = [
        'folders' => ['Endless folders', 'An archive without a bottom, sent slowly.'],
        'secrets' => ['Decoy .env file', 'With an API key made for each visitor. Using it is a catch.'],
        'token' => ['Guest token', 'Changing it to get more rights is a catch.'],
        'notice' => ['Note to AI agents', 'Says they have no permission and asks them to confirm. Only an AI does.'],
        'login' => ['Decoy sign-in', 'Slow, and never right. The third password is a catch.'],
    ];

    public static function e($text)
    {
        return htmlspecialchars((string) $text, ENT_QUOTES | ENT_SUBSTITUTE, 'UTF-8');
    }

    public static function duration($seconds)
    {
        $seconds = (int) $seconds;
        if ($seconds < 60) {
            return "$seconds s";
        }
        if ($seconds < 3600) {
            return intdiv($seconds, 60) . ' min';
        }
        return intdiv($seconds, 3600) . ' h ' . intdiv($seconds % 3600, 60) . ' min';
    }

    public static function style()
    {
        return '<style>
.bogtrap table { width: 100%; border-collapse: collapse; }
.bogtrap th, .bogtrap td { text-align: left; vertical-align: top; padding: 8px 12px; border-bottom: 1px solid rgba(128,128,128,.25); }
.bogtrap .numbers { display: flex; flex-wrap: wrap; gap: 12px 40px; margin: 0 0 20px; }
.bogtrap .numbers b { display: block; font-size: 24px; }
.bogtrap .note { padding: 10px 14px; border-radius: 6px; margin: 0 0 16px; background: rgba(215,155,54,.2); }
.bogtrap .note.bad { background: rgba(179,38,30,.15); }
.bogtrap .small { opacity: .75; font-size: 90%; }
.bogtrap label { display: block; margin: 0 0 12px; }
.bogtrap form.inline { display: inline; }
.bogtrap section { margin: 0 0 32px; }
</style>';
    }

    public static function numbers(array $status)
    {
        $items = [
            'Blocked now' => $status['blocked'],
            'Caught' => $status['caught'],
            'Time they lost' => self::duration($status['held_seconds']),
            'Requests checked' => $status['checks'],
        ];
        $html = '<div class="numbers">';
        foreach ($items as $name => $value) {
            $html .= '<div>' . self::e($name) . '<b>' . self::e($value) . '</b></div>';
        }
        return $html . '</div>';
    }

    /** @param callable|null $buttons gets a visitor, returns HTML for the last column */
    public static function visitors(array $visitors, $buttons = null)
    {
        $rows = '';
        foreach ($visitors as $v) {
            $state = $v['blocked'] ? 'Blocked' : ($v['caught_at'] ? 'Caught' : 'Suspicious');
            $rows .= '<tr><td>' . self::e($v['address']) . '</td><td>' . (int) $v['score'] . '</td><td>'
                . implode('<br>', array_map([self::class, 'e'], $v['reasons'])) . '</td><td>' . self::e($v['host'] ?: '-')
                . '</td><td>' . gmdate('Y-m-d H:i', (int) $v['last_at']) . '</td><td>' . $state . '</td>'
                . ($buttons ? '<td>' . $buttons($v) . '</td>' : '') . '</tr>';
        }
        if ($rows === '') {
            return '<p class="small">Nobody yet.</p>';
        }
        return '<table><thead><tr><th>Address</th><th>Points</th><th>Why</th><th>Site</th><th>Last seen (UTC)</th><th>State</th>'
            . ($buttons ? '<th></th>' : '') . "</tr></thead><tbody>$rows</tbody></table>";
    }

    /** Settings from a form, checked. The gate checks them again. */
    public static function changes(array $form)
    {
        $prefix = trim(isset($form['prefix']) ? (string) $form['prefix'] : '');
        if (!preg_match('/\A[a-z0-9][a-z0-9-]{2,39}\z/', $prefix)) {
            throw new RuntimeException('The path of the decoys is 3 to 40 lower case letters, digits and dashes.');
        }
        $hours = isset($form['block_hours']) ? (string) $form['block_hours'] : '';
        if (!preg_match('/\A\d{1,4}\z/', $hours) || $hours < 1 || $hours > 8760) {
            throw new RuntimeException('Block for 1 to 8760 hours.');
        }
        $changes = [
            'prefix' => $prefix,
            'block' => !empty($form['block']),
            'block_hours' => (int) $hours,
            'allow' => Modules_Bogtrap_Gate::networks(isset($form['allow']) ? (string) $form['allow'] : ''),
        ];
        foreach (array_keys(self::TRAPS) as $trap) {
            $changes[$trap] = !empty($form[$trap]);
        }
        return $changes;
    }
}
