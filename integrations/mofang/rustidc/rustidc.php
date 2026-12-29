<?php
declare(strict_types=1);

// Server module for existing services. Only the operator can bind a host.
require_once __DIR__ . '/RustIdcBridge.php';

function rustidc_MetaData(): array
{
    return ['DisplayName' => 'RustIDC', 'APIVersion' => '1.1.0'];
}

function rustidc_ConfigOptions(): array
{
    return [];
}

function rustidc_TestLink($params): array
{
    try {
        RustIdcBridge::configured()->test();
        $result = ['server_status' => 1, 'msg' => '已连接 RustIDC'];
    } catch (Throwable $e) {
        $result = ['server_status' => 0, 'msg' => '请检查 RustIDC 配置、证书与密钥'];
    }
    return ['status' => 200, 'data' => $result];
}

function rustidc_Status($params): array
{
    try {
        return RustIdcBridge::configured()->status($params);
    } catch (Throwable $e) {
        return ['status' => 'error', 'msg' => '请检查实例绑定、权限与连接'];
    }
}

function rustidc_Sync($params): array
{
    return RustIdcBridge::dispatch($params, 'sync');
}

function rustidc_On($params): array
{
    return RustIdcBridge::dispatch($params, 'start');
}

function rustidc_Off($params): array
{
    return RustIdcBridge::dispatch($params, 'stop');
}

function rustidc_Reboot($params): array
{
    return RustIdcBridge::dispatch($params, 'reboot');
}
