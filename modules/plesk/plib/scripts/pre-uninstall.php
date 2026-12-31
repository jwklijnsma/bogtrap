<?php
pm_Context::init('bogtrap');
try {
    pm_ApiCli::callSbin('host', ['remove']);
} catch (pm_Exception $x) {
    echo $x->getMessage(), "\n";
    exit(1);
}
exit(0);
