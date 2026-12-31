<?php
// Started by panels.sh, with a gate on port 17001.
set_error_handler(function ($no, $text, $file, $line) { throw new ErrorException($text, 0, $no, $file, $line); });
$modules = __DIR__ . '/../../modules';
require __DIR__ . '/plesk_stubs.php';
// The extension finds the token and the gate in fixed places.
$code = file_get_contents("$modules/shared/Gate.php");
$code = str_replace(['/etc/bogtrap/panel.token', '127.0.0.1:7001'], [getenv('BOGTRAP_TOKEN_FILE'), '127.0.0.1:17001'], $code);
eval('?>' . $code);
require "$modules/shared/Page.php";
require "$modules/plesk/plib/controllers/IndexController.php";

function expect($ok, $what) { if (!$ok) { fwrite(STDERR, "Plesk: $what\n"); exit(1); } }
function run($action, $post = null) { $c = new IndexController(); $c->request->post = $post; $c->{$action . 'Action'}(); return $c; }

$views = "$modules/plesk/plib/views/scripts/index";
$c = run('index', ['address' => ' 203.0.113.9 ', 'do' => 'block']);
expect($c->request->messages === ['info: 203.0.113.9 is blocked for 24 hours.'], 'block: ' . implode($c->request->messages));
$html = run('index')->view->render("$views/index.phtml");
expect(strpos($html, '203.0.113.9') !== false && strpos($html, 'Blocked by hand') !== false, 'the list');
$c = run('index', ['address' => 'nonsense', 'do' => 'block']);
expect(strpos($c->request->messages[0], 'error: The gate refused') === 0, 'nonsense');
$c = run('index', ['address' => '203.0.113.9', 'do' => 'release']);
expect($c->request->messages === ['info: 203.0.113.9 may come in again.'], 'release');

$c = run('settings');
expect($c->view->form->getValue('prefix') === 'finance-export', 'the form shows the settings');
$post = ['prefix' => 'old-exports', 'block' => '1', 'block_hours' => '12', 'allow' => "192.168.1.0/24", 'folders' => '1'];
$c = run('settings', $post);
expect(strpos($c->request->messages[0], 'info: Saved') === 0, 'save: ' . implode($c->request->messages));
expect(run('settings')->view->form->getValue('prefix') === 'old-exports', 'saved');
$c = run('settings', ['prefix' => 'A B'] + $post);
expect(strpos($c->request->messages[0], 'error:') === 0, 'a strange path');
