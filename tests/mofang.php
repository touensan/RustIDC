<?php
declare(strict_types=1);
if (PHP_SAPI !== 'cli') exit;
require_once __DIR__ . '/../integrations/mofang/rustidc/rustidc.php';

function check($ok): void {
    if (!$ok) throw new LogicException('RustIDC contract failure');
}
function rejected(callable $fn): void {
    try { $fn(); } catch (RuntimeException | InvalidArgumentException $expected) { return; }
    throw new LogicException('Expected rejection');
}

$id = 'I' . str_repeat('a', 32);
$host = ['hostid' => 11, 'userid' => '42', 'domain' => 'untrusted.invalid'];
$config = [
    'origin' => 'https://idc.example.invalid',
    'token' => 'by_' . bin2hex(random_bytes(32)),
    'bindings' => ['11' => ['user' => 42, 'instance' => $id]],
];
$writes = [];
$calls = 0;
$caps = ['sync', 'start', 'stop', 'reboot'];
$client = new RustIdcBridge($config, function ($url, $headers, $body) use (
    $config, $id, &$writes, &$calls, &$caps
) {
    ++$calls;
    $root = $config['origin'] . '/api/v1/open/';
    check(in_array('Authorization: Bearer ' . $config['token'], $headers, true));
    if ($url === $root . 'wallet') return ['balance' => 0, 'frozen' => 0];
    if ($body === null) {
        check($url === $root . 'instances/' . $id);
        return ['id' => $id, 'capabilities' => $caps, 'powerStatus' => 'off'];
    }
    check($url === $root . 'instances/' . $id . '/actions');
    check(in_array('X-RustIDC: 1', $headers, true));
    check(in_array('Content-Type: application/json', $headers, true));
    $key = current(preg_grep('/^Idempotency-Key: [a-f0-9]{32}$/D', $headers));
    check($key && !isset($writes[$key]));
    $writes[$key] = json_decode($body, true)['action'];
    return ['id' => 'A' . str_repeat('b', 32)];
});

rejected(fn() => new RustIdcBridge(['origin' => 'http://example.invalid'] + $config));
rejected(fn() => $client->status(['userid' => '9'] + $host));
rejected(fn() => $client->status(['hostid' => '99'] + $host));
rejected(fn() => $client->status(['hostid' => '11']));
check($calls === 0);
$client->test();
check($client->status($host)['data']['status'] === 'off');
foreach ($caps as $action) check($client->action($host, $action)['status'] === 'success');
rejected(fn() => $client->action($host, 'delete'));
check(array_values($writes) === $caps);
$caps = [];
rejected(fn() => $client->action($host, 'stop'));
check(count($writes) === 4);
putenv('RUSTIDC_MOFANG_CONFIG=' . __DIR__ . '/absent');
check(rustidc_TestLink([])['data']['server_status'] === 0);
check(rustidc_On($host)['status'] === 'error');
echo "PASS RustIDC module bindings, status, four actions, API headers, missing configuration and denied capabilities\n";
