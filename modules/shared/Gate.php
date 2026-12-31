<?php
/** Talks to the gate on this server. Used by the DirectAdmin plugin and the Plesk extension. */
class Modules_Bogtrap_Gate
{
    private $url;
    private $token;

    public function __construct($tokenFile = '/etc/bogtrap/panel.token', $url = 'http://127.0.0.1:7001')
    {
        $token = is_readable($tokenFile) ? trim((string) file_get_contents($tokenFile)) : '';
        if ($token === '') {
            throw new RuntimeException("Cannot read $tokenFile. Is the installation finished?");
        }
        $this->token = $token;
        $this->url = $url;
    }

    private function call($method, $path, $body = null)
    {
        $headers = "Authorization: Bearer {$this->token}\r\nAccept: application/json\r\n";
        $options = ['method' => $method, 'timeout' => 5, 'ignore_errors' => true, 'follow_location' => 0];
        if ($body !== null) {
            $headers .= "Content-Type: application/json\r\n";
            $options['content'] = json_encode($body);
        }
        $options['header'] = $headers;
        $context = stream_context_create(['http' => $options]);
        $stream = @fopen($this->url . $path, 'r', false, $context);
        if (!$stream) {
            throw new RuntimeException('The gate does not answer. Look at: systemctl status bogtrap-gate');
        }
        $answer = json_decode((string) stream_get_contents($stream), true);
        $lines = stream_get_meta_data($stream)['wrapper_data'];
        fclose($stream);
        $status = preg_match('#^HTTP/\S+ (\d+)#', $lines[0], $m) ? (int) $m[1] : 0;
        if ($status !== 200) {
            $why = is_array($answer) && isset($answer['error']) ? $answer['error'] : "HTTP $status";
            throw new RuntimeException("The gate refused: $why.");
        }
        return $answer;
    }

    public function status()
    {
        return $this->call('GET', '/admin/v1/status');
    }

    public function visitors()
    {
        return $this->call('GET', '/admin/v1/visitors');
    }

    public function policy()
    {
        return $this->call('GET', '/admin/v1/policy');
    }

    public function savePolicy(array $changes)
    {
        $this->call('PUT', '/admin/v1/policy', array_merge($this->policy(), $changes));
    }

    public function block($address, $hours, $note)
    {
        return $this->call('POST', '/admin/v1/blocks', ['address' => $address, 'hours' => (int) $hours, 'note' => $note]);
    }

    /** Lets an address in again. False when the gate does not know it. */
    public function release($address)
    {
        foreach ($this->visitors() as $visitor) {
            if ($visitor['address'] === $address) {
                $this->call('DELETE', '/admin/v1/visitors/' . rawurlencode($visitor['id']));
                return true;
            }
        }
        return false;
    }

    /** Never blocks this address or network again. */
    public function allow($address)
    {
        $allow = $this->policy()['allow'];
        $allow[] = self::network($address);
        $this->savePolicy(['allow' => array_values(array_unique($allow))]);
        $this->release($address);
    }

    /** One address, or a network: 203.0.113.7, 203.0.113.0/24, 2001:db8::/64. Throws when it is neither. */
    public static function network($text)
    {
        $parts = explode('/', trim($text), 2);
        $v4 = filter_var($parts[0], FILTER_VALIDATE_IP, FILTER_FLAG_IPV4) !== false;
        if (!$v4 && filter_var($parts[0], FILTER_VALIDATE_IP, FILTER_FLAG_IPV6) === false) {
            throw new RuntimeException("$text is not an IP address or network.");
        }
        $most = $v4 ? 32 : 128;
        $size = isset($parts[1]) ? $parts[1] : (string) $most;
        if (!preg_match('/\A\d{1,3}\z/', $size) || (int) $size > $most) {
            throw new RuntimeException("$text is not an IP address or network.");
        }
        return $parts[0] . '/' . (int) $size;
    }

    /** The "never block" field: one per line. */
    public static function networks($text)
    {
        $lines = preg_split('/[\s,]+/', $text, -1, PREG_SPLIT_NO_EMPTY);
        return array_values(array_unique(array_map([self::class, 'network'], $lines)));
    }
}
