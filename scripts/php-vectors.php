<?php

use Illuminate\Contracts\Console\Kernel;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Http;
use MoamalatPay\Http\Controllers\ConfigController;
use MoamalatPay\Http\Controllers\NotificationController;
use MoamalatPay\Http\Requests\GenerateSecureKeyRequest;
use MoamalatPay\Refund;
use MoamalatPay\Transaction;

if ($argc < 2) {
    fwrite(STDERR, "usage: php scripts/php-vectors.php /path/to/laravel-app-with-alifaraun-laravel-moamalat-pay\n");
    exit(1);
}

$base = rtrim($argv[1], '/');
require $base.'/vendor/autoload.php';
$app = require $base.'/bootstrap/app.php';
$app->make(Kernel::class)->bootstrap();

function configure(array $credentials): void
{
    config([
        'moamalat-pay.merchant_id' => $credentials['merchant_id'],
        'moamalat-pay.terminal_id' => $credentials['terminal_id'],
        'moamalat-pay.key' => $credentials['key'],
        'moamalat-pay.notification.key' => $credentials['notification_key'] ?? null,
        'moamalat-pay.production' => $credentials['production'] ?? false,
    ]);
}

$credentials = [
    'package_tests' => [
        'merchant_id' => '10004188779',
        'terminal_id' => '49077229',
        'key' => '39353638663431622D303136622D343235322D623330632D383361633838383965373965',
        'notification_key' => '39353638663431622D303136622D343235322D623330632D383361633838383965373965',
    ],
    'lowercase_key' => [
        'merchant_id' => '10001',
        'terminal_id' => '20002',
        'key' => '3132333435363738396162636465660a0b0c0d0e0f',
        'notification_key' => 'a1b2c3d4e5f60718293a4b5c6d7e8f90',
    ],
    'odd_notification_key' => [
        'merchant_id' => '10001',
        'terminal_id' => '20002',
        'key' => '3132333435363738396162636465660a0b0c0d0e0f',
        'notification_key' => 'a1b2c',
    ],
    'empty_notification_key' => [
        'merchant_id' => '10001',
        'terminal_id' => '20002',
        'key' => '3132333435363738396162636465660a0b0c0d0e0f',
        'notification_key' => '',
    ],
];

$checkouts = [];
foreach ([
    ['package_tests', ['MID' => '10004188779', 'TID' => '49077229', 'amount' => '1000', 'merchantReference' => '475217323']],
    ['package_tests', ['MID' => '10004188779', 'TID' => '49077229', 'amount' => '1']],
    ['lowercase_key', ['MID' => '10001', 'TID' => '20002', 'amount' => '257090', 'merchantReference' => 'order-42']],
    ['lowercase_key', ['MID' => '10001', 'TID' => '20002', 'amount' => '999999999', 'merchantReference' => 'طلب 7&x=y']],
] as [$name, $query]) {
    configure($credentials[$name]);
    $response = (new ConfigController)->generateSecureKey(GenerateSecureKeyRequest::create('/', 'GET', $query))->getData(true);
    $checkouts[] = [
        'credentials' => $name,
        'amount' => (int) $query['amount'],
        'merchant_reference' => $query['merchantReference'] ?? '',
        'date_time_local_trxn' => $response['DateTimeLocalTrxn'],
        'secure_hash' => $response['secureHash'],
    ];
}

$sent = [];
Http::fake(function ($request) use (&$sent) {
    $sent[] = ['url' => $request->url(), 'body' => $request->data()];

    if (str_ends_with($request->url(), 'RefundTransaction')) {
        return Http::response(['Message' => 'Approved', 'Success' => true, 'RefNumber' => '991']);
    }

    return Http::response([
        'Message' => null,
        'Success' => true,
        'TotalCountAllTransaction' => 1,
        'Transactions' => [['DateTransactions' => [['Status' => 'Approved', 'AmountTrxn' => '1000']]]],
    ]);
});

$requests = [];
foreach (['package_tests', 'lowercase_key'] as $name) {
    configure($credentials[$name]);
    new Transaction('224601434990', '475217323');
    (new Refund)->refundBySystemReference('1233317', 500);
    (new Refund)->refundByNetworkReference('224601434990', '250');
}
configure($credentials['package_tests'] + ['production' => true]);
new Transaction('', 'only-merchant-reference');
foreach ($sent as $request) {
    $requests[] = $request;
}

$fixture = json_decode(file_get_contents($base.'/vendor/alifaraun/laravel-moamalat-pay/tests/_fixtures/transactions/verfied.json'), true);
$valid = function (array $payload, string $notificationKey): string {
    $message = "Amount={$payload['Amount']}&Currency={$payload['Currency']}&DateTimeLocalTrxn={$payload['DateTimeLocalTrxn']}&MerchantId={$payload['MerchantId']}&TerminalId={$payload['TerminalId']}";

    return strtoupper(hash_hmac('sha256', $message, pack('H*', $notificationKey)));
};

$numeric = [
    'MerchantId' => 10001,
    'TerminalId' => 20002,
    'DateTimeLocalTrxn' => 20240102030405,
    'Amount' => 12.5,
    'Currency' => 434,
    'TxnType' => 1,
    'ActionCode' => '00',
];
$wholeFloat = ['Amount' => 1000.0] + $numeric;
$notifications = [
    ['package_tests', 'fixture as sent', $fixture],
    ['package_tests', 'fixture with a recomputed hash', ['SecureHash' => $valid($fixture, $credentials['package_tests']['notification_key'])] + $fixture],
    ['package_tests', 'lowercase hash', ['SecureHash' => strtolower($valid($fixture, $credentials['package_tests']['notification_key']))] + $fixture],
    ['package_tests', 'tampered amount', ['Amount' => '1001', 'SecureHash' => $valid($fixture, $credentials['package_tests']['notification_key'])] + $fixture],
    ['package_tests', 'invalid hash', ['SecureHash' => 'Invaild hash for testing unverfied'] + $fixture],
    ['package_tests', 'missing hash', array_diff_key($fixture, ['SecureHash' => true])],
    ['lowercase_key', 'json numbers', ['SecureHash' => $valid($numeric, $credentials['lowercase_key']['notification_key'])] + $numeric],
    ['lowercase_key', 'json whole float', ['SecureHash' => $valid(['Amount' => '1000'] + $wholeFloat, $credentials['lowercase_key']['notification_key'])] + $wholeFloat],
    ['lowercase_key', 'missing currency signed as empty', ['SecureHash' => $valid(['Currency' => ''] + $numeric, $credentials['lowercase_key']['notification_key'])] + array_diff_key($numeric, ['Currency' => true])],
    ['lowercase_key', 'boolean currency signed as 1', ['Currency' => true, 'SecureHash' => $valid(['Currency' => '1'] + $numeric, $credentials['lowercase_key']['notification_key'])] + $numeric],
    ['odd_notification_key', 'odd length key padded with a zero nibble', ['SecureHash' => $valid($numeric, $credentials['odd_notification_key']['notification_key'])] + $numeric],
    ['empty_notification_key', 'hash forged with an empty key', ['SecureHash' => $valid($numeric, '')] + $numeric],
    ['lowercase_key', 'array amount', ['Amount' => ['1000'], 'SecureHash' => $valid(['Amount' => 'Array'] + $numeric, $credentials['lowercase_key']['notification_key'])] + $numeric],
];

$controller = new NotificationController;
$verify = new ReflectionMethod($controller, 'validateSecureHas');
$results = [];
foreach ($notifications as [$name, $description, $payload]) {
    configure($credentials[$name]);
    $request = Request::create('/', 'POST', [], [], [], ['CONTENT_TYPE' => 'application/json'], json_encode($payload, JSON_PRESERVE_ZERO_FRACTION));
    $results[] = [
        'credentials' => $name,
        'description' => $description,
        'body' => json_encode($payload, JSON_PRESERVE_ZERO_FRACTION | JSON_UNESCAPED_UNICODE),
        'verified' => $verify->invoke(
            $controller,
            $request->input('SecureHash'),
            $request->input('Amount'),
            $request->input('Currency'),
            $request->input('DateTimeLocalTrxn'),
            $request->input('MerchantId'),
            $request->input('TerminalId'),
        ),
    ];
}

$floats = [];
foreach ([0.1, 12.5, 1000.0, 1.0e14, 1.0e15, 1.5e15, 1.0e20, 0.0001, 0.00001, -2.5, 123456789.125, 0.30000000000000004, 1234567.123456789, 99999999999999.99, -0.0, 1.0e-10, 5e-324, 1.7976931348623157e308, 25.75, 0.5] as $float) {
    $floats[] = ['json' => json_encode($float, JSON_PRESERVE_ZERO_FRACTION), 'php' => "$float"];
}

echo json_encode([
    'credentials' => $credentials,
    'checkouts' => $checkouts,
    'requests' => $requests,
    'notifications' => $results,
    'float_strings' => $floats,
], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION).PHP_EOL;
