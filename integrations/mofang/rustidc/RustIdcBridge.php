<?php
declare(strict_types=1);

final class RustIdcBridge
{
    private $config;
    private $send;

    public static function configured(): self
    {
        $file = getenv('RUSTIDC_MOFANG_CONFIG') ?: '/etc/rustidc-mofang.json';
        $config = json_decode((string) @file_get_contents($file), true, 16, JSON_THROW_ON_ERROR);
        return new self($config);
    }

    public function __construct(array $config, ?callable $transport = null)
    {
        if (!preg_match('~^https://[a-zA-Z0-9.-]+(?::[0-9]{1,5})?$~D', $config['origin'] ?? '')
            || !filter_var($config['origin'], FILTER_VALIDATE_URL)
            || !preg_match('/^by_[0-9a-f]{64}$/D', $config['token'] ?? '')) {
            throw new InvalidArgumentException('Invalid RustIDC configuration');
        }
        $this->config = $config;
        $this->send = $transport ?? [self::class, 'https'];
    }

    private static function https(string $url, array $headers, ?string $body): array
    {
        $ch = curl_init($url);
        try {
            $options = [
                CURLOPT_RETURNTRANSFER => true, CURLOPT_FOLLOWLOCATION => false,
                CURLOPT_CONNECTTIMEOUT => 5, CURLOPT_TIMEOUT => 35,
                CURLOPT_SSL_VERIFYHOST => 2, CURLOPT_SSL_VERIFYPEER => true,
                CURLOPT_HTTPHEADER => $headers,
            ];
            if ($body !== null) {
                $options[CURLOPT_POST] = true;
                $options[CURLOPT_POSTFIELDS] = $body;
            }
            if (!curl_setopt_array($ch, $options)) {
                throw new RuntimeException('cURL configuration failed');
            }
            $data = curl_exec($ch);
            if ($data === false || curl_getinfo($ch, CURLINFO_HTTP_CODE) !== 200) {
                throw new RuntimeException('RustIDC request failed');
            }
            return json_decode($data, true, 64, JSON_THROW_ON_ERROR);
        } finally {
            curl_close($ch);
        }
    }

    private function request(string $path, ?string $action = null): array
    {
        $headers = ['Authorization: Bearer ' . $this->config['token'], 'Accept: application/json'];
        $body = null;
        if ($action !== null) {
            $headers[] = 'Content-Type: application/json';
            $headers[] = 'X-RustIDC: 1';
            $headers[] = 'Idempotency-Key: ' . bin2hex(random_bytes(16));
            $body = json_encode(['action' => $action], JSON_THROW_ON_ERROR);
        }
        return ($this->send)($this->config['origin'] . '/api/v1/open/' . $path, $headers, $body);
    }

    public function test(): void
    {
        $wallet = $this->request('wallet');
        if (!isset($wallet['balance'], $wallet['frozen'])) {
            throw new UnexpectedValueException('Invalid wallet response');
        }
    }

    private function instance(array $params): array
    {
        $host = (string) ($params['hostid'] ?? $params['serviceid'] ?? '');
        $user = (string) ($params['userid'] ?? '');
        $binding = $this->config['bindings'][$host] ?? [];
        $id = $binding['instance'] ?? '';
        if (!preg_match('/^[1-9][0-9]*$/D', $host) || !preg_match('/^[1-9][0-9]*$/D', $user)
            || (string) ($binding['user'] ?? '') !== $user || !preg_match('/^I[0-9a-f]{32}$/D', $id)) {
            throw new RuntimeException('Unbound host');
        }
        $instance = $this->request('instances/' . $id);
        if (($instance['id'] ?? null) !== $id) {
            throw new UnexpectedValueException('Instance mismatch');
        }
        return $instance;
    }

    public function status(array $params): array
    {
        $info = $this->instance($params);
        $states = ['on' => '开机', 'off' => '关机', 'suspend' => '已暂停', 'process' => '处理中',
            'waiting' => '等待中', 'wait' => '等待中', 'wait_reboot' => '等待重启', 'cold_migrate' => '冷迁移中'];
        $power = $info['powerStatus'] ?? '';
        $state = isset($states[$power]) ? $power : 'unknown';
        return ['status' => 'success', 'data' => ['status' => $state, 'des' => $states[$state] ?? '状态未知']];
    }

    public function action(array $params, string $action): array
    {
        $info = $this->instance($params);
        if (!in_array($action, ['start', 'stop', 'reboot', 'sync'], true)
            || !in_array($action, $info['capabilities'] ?? [], true)) {
            throw new RuntimeException('Unsupported action');
        }
        $op = $this->request('instances/' . $info['id'] . '/actions', $action);
        if (!preg_match('/^A[0-9a-f]{32}$/D', $op['id'] ?? '')) {
            throw new UnexpectedValueException('Operation unconfirmed');
        }
        return ['status' => 'success', 'msg' => '操作已受理，请同步状态核对结果'];
    }

    public static function dispatch(array $params, string $action): array
    {
        try {
            return self::configured()->action($params, $action);
        } catch (Throwable $e) {
            // Never disclose the upstream response or automatically repeat a power request.
            return ['status' => 'error', 'msg' => '操作未确认，请核对绑定、权限和实例状态后再试'];
        }
    }
}
