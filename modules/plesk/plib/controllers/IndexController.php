<?php
/** Only for administrators: the settings are for the whole server. */
class IndexController extends pm_Controller_Action
{
    protected $_accessLevel = ['admin'];

    private $gate;

    public function init()
    {
        parent::init();
        $this->view->pageTitle = 'Bogtrap';
        $this->view->tabs = [
            ['title' => 'Visitors', 'action' => 'index'],
            ['title' => 'Settings', 'action' => 'settings'],
        ];
    }

    private function gate()
    {
        if (!$this->gate) {
            $this->gate = new Modules_Bogtrap_Gate();
        }
        return $this->gate;
    }

    public function indexAction()
    {
        $form = new pm_Form_Simple();
        $form->addElement('text', 'address', ['label' => 'IP address', 'required' => true]);
        $form->addElement('select', 'do', [
            'label' => 'What to do',
            'multiOptions' => [
                'block' => 'Block for 24 hours',
                'release' => 'Let in again',
                'allow' => 'Never block',
            ],
            'value' => 'block',
        ]);
        $form->addControlButtons(['cancelHidden' => true, 'sendTitle' => 'Apply']);
        $this->view->form = $form;
        $this->view->status = null;

        if ($this->getRequest()->isPost() && $form->isValid($this->getRequest()->getPost())) {
            $address = trim($form->getValue('address'));
            try {
                switch ($form->getValue('do')) {
                    case 'block':
                        $this->gate()->block($address, 24, 'Plesk');
                        $done = "$address is blocked for 24 hours.";
                        break;
                    case 'allow':
                        $this->gate()->allow($address);
                        $done = "$address is never blocked from now on.";
                        break;
                    default:
                        $done = $this->gate()->release($address)
                            ? "$address may come in again."
                            : "$address was not blocked.";
                }
                $this->_status->addMessage('info', $done);
            } catch (RuntimeException $x) {
                $this->_status->addMessage('error', $x->getMessage());
            }
            $this->_helper->json(['redirect' => pm_Context::getBaseUrl()]);
            return;
        }
        try {
            $this->view->status = $this->gate()->status();
            $this->view->policy = $this->gate()->policy();
            $this->view->visitors = array_slice($this->gate()->visitors(), 0, 200);
        } catch (RuntimeException $x) {
            $this->view->status = null;
            $this->view->problem = $x->getMessage();
        }
    }

    public function settingsAction()
    {
        try {
            $policy = $this->gate()->policy();
        } catch (RuntimeException $x) {
            $this->_status->addMessage('error', $x->getMessage());
            $this->_redirect('index/index');
            return;
        }
        $form = new pm_Form_Simple();
        $form->addElement('checkbox', 'block', [
            'label' => 'Block caught visitors',
            'description' => 'On every website of this server. Off: only watch.',
            'value' => $policy['block'],
        ]);
        $form->addElement('text', 'block_hours', [
            'label' => 'Block for (hours)', 'required' => true, 'value' => $policy['block_hours'],
        ]);
        $form->addElement('text', 'prefix', [
            'label' => 'Path of the decoys',
            'description' => 'Choose your own: attackers can know the default. No website here may use this path.',
            'required' => true,
            'value' => $policy['prefix'],
        ]);
        $form->addElement('textarea', 'allow', [
            'label' => 'Never block',
            'description' => 'One address or network per line.',
            'rows' => 5,
            'value' => implode("\n", $policy['allow']),
        ]);
        foreach (Modules_Bogtrap_Page::TRAPS as $trap => $text) {
            $form->addElement('checkbox', $trap, [
                'label' => $text[0], 'description' => $text[1], 'value' => $policy[$trap],
            ]);
        }
        $form->addControlButtons(['cancelLink' => pm_Context::getBaseUrl()]);

        if ($this->getRequest()->isPost() && $form->isValid($this->getRequest()->getPost())) {
            try {
                $this->gate()->savePolicy(Modules_Bogtrap_Page::changes($form->getValues()));
                $this->_status->addMessage('info', 'Saved. A new path is in use as soon as Apache has reloaded.');
            } catch (RuntimeException $x) {
                $this->_status->addMessage('error', $x->getMessage());
            }
            $this->_helper->json(['redirect' => pm_Context::getActionUrl('index', 'settings')]);
            return;
        }
        $this->view->form = $form;
    }
}
