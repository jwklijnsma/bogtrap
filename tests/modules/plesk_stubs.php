<?php
// As much of Plesk as the extension uses, to run its controller without Plesk.
class pm_Context
{
    public static function getBaseUrl() { return '/modules/bogtrap/'; }
    public static function getActionUrl($c, $a) { return "/modules/bogtrap/index.php/$c/$a"; }
}
class pm_Form_Simple
{
    public $values = [];
    public function addElement($type, $name, $options = []) { $this->values[$name] = isset($options['value']) ? $options['value'] : null; }
    public function addControlButtons($options) { }
    public function isValid($data) { foreach ($this->values as $k => $_) { $this->values[$k] = isset($data[$k]) ? $data[$k] : null; } return true; }
    public function getValue($name) { return $this->values[$name]; }
    public function getValues() { return $this->values; }
    public function __toString() { return '<form></form>'; }
}
class Fake
{
    public $messages = [], $post = null, $redirect = null;
    public function isPost() { return $this->post !== null; }
    public function getPost() { return $this->post; }
    public function addMessage($kind, $text) { $this->messages[] = "$kind: $text"; }
    public function json($data) { $this->redirect = $data['redirect']; }
}
#[AllowDynamicProperties]
class View
{
    public function renderTabs($tabs) { return ''; }
    public function render($file) { ob_start(); include $file; return ob_get_clean(); }
}
#[AllowDynamicProperties]
class pm_Controller_Action
{
    public $view, $_status, $_helper, $request;
    public function __construct() { $this->view = new View(); $this->_status = $this->_helper = $this->request = new Fake(); $this->init(); }
    public function init() { }
    public function getRequest() { return $this->request; }
    public function _redirect($to) { $this->request->redirect = $to; }
}
