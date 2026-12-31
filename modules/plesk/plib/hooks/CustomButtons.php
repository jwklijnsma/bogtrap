<?php
class Modules_Bogtrap_CustomButtons extends pm_Hook_CustomButtons
{
    public function getButtons()
    {
        return [[
            'place' => self::PLACE_ADMIN_NAVIGATION,
            'title' => 'Bogtrap',
            'description' => 'Decoys for AI attack agents',
            'icon' => pm_Context::getBaseUrl() . 'icon.png',
            'link' => pm_Context::getBaseUrl(),
        ]];
    }
}
