<?php
// Plesk runs this without root rights; sbin/host has them.
pm_Context::init('bogtrap');
try {
    $result = pm_ApiCli::callSbin('host', ['setup'], pm_ApiCli::RESULT_FULL);
} catch (pm_Exception $x) {
    $result = ['code' => 1, 'stdout' => '', 'stderr' => $x->getMessage()];
}
echo $result['stdout'];
if ($result['code'] !== 0) {
    echo $result['stderr'], "\n";
    exit(1);
}
exit(0);
