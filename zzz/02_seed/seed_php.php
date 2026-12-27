<?php
/**
 * 向 Redis 写入 PHP serialize 代表键，供 RedisME「PhpSerial」查看。
 *
 * 需 PHP 8.0+。键前缀 RedisME:enc:php:。Person 整合对象一次覆盖嵌套、集合、中文和空值。
 *
 * 用法:
 *   php seed_php.php
 *   php seed_php.php 127.0.0.1 16379 <password> --db 0
 */

const PREFIX = 'RedisME:enc:php:';

// C: 样例仍走 Serializable；PHP 8.1+ 会报弃用，不影响写出
error_reporting(E_ALL & ~E_DEPRECATED);

class DemoPoint
{
    public function __construct(
        public int $x,
        public int $y,
    ) {}
}

class DemoPerson
{
    public function __construct(
        public int $id,
        public string $name,
        public bool $active,
        public float $score,
        public ?string $nickname,
        public DemoPoint $home,
        public array $tags,
        public array $attrs,
    ) {}
}

/** C: 自定义序列化；界面只保留类名 */
class DemoBox implements Serializable
{
    public function serialize(): string
    {
        return 'qa-box';
    }

    public function unserialize(string $data): void
    {
    }
}

class DemoUser
{
    public int $id;
    public string $name;
    public bool $active;
    protected string $email;
    private string $secret;

    public function __construct(int $id, string $name, bool $active, string $email, string $secret)
    {
        $this->id = $id;
        $this->name = $name;
        $this->active = $active;
        $this->email = $email;
        $this->secret = $secret;
    }
}

function person_sample(): DemoPerson
{
    return new DemoPerson(
        1001,
        '张三',
        true,
        98.5,
        null,
        new DemoPoint(3, 4),
        ['redis', 'qa'],
        ['city' => '北京', 'level' => 3],
    );
}

function build_samples(): array
{
    $m = [];
    $m[PREFIX . 'string'] = 'hello-phpserial';
    $m[PREFIX . 'int'] = 42;
    $m[PREFIX . 'null'] = null;
    $m[PREFIX . 'person'] = person_sample();
    $m[PREFIX . 'user'] = new DemoUser(1001, 'Alice', true, 'alice@example.com', 'top-secret');
    $m[PREFIX . 'nested'] = [
        'list' => [1, 2, ['n' => '中文']],
        'point' => new DemoPoint(9, 0),
        'raw' => "bin\x00ary",
    ];
    $m[PREFIX . 'custom'] = new DemoBox();
    return $m;
}

class RedisCli
{
    /** @var resource */
    private $sock;

    public function __construct(string $host, int $port)
    {
        $sock = @stream_socket_client("tcp://$host:$port", $errno, $errstr, 10);
        if ($sock === false) {
            fwrite(STDERR, "连接 Redis 失败: $errstr ($errno)\n");
            exit(1);
        }
        stream_set_timeout($sock, 10);
        $this->sock = $sock;
    }

    public function close(): void
    {
        fclose($this->sock);
    }

    public function auth(string $password): void
    {
        $this->cmd(['AUTH', $password]);
        $this->readOk();
    }

    public function select(int $db): void
    {
        $this->cmd(['SELECT', (string) $db]);
        $this->readOk();
    }

    public function set(string $key, string $value): void
    {
        $this->cmd(['SET', $key, $value]);
        $this->readOk();
    }

    public function delete(string $key): void
    {
        $this->cmd(['DEL', $key]);
        $this->readInteger();
    }

    public function hset(string $key, string $field, string $value): void
    {
        $this->cmd(['HSET', $key, $field, $value]);
        $this->readInteger();
    }

    public function rpush(string $key, string $value): void
    {
        $this->cmd(['RPUSH', $key, $value]);
        $this->readInteger();
    }

    public function sadd(string $key, string $member): void
    {
        $this->cmd(['SADD', $key, $member]);
        $this->readInteger();
    }

    public function zadd(string $key, float $score, string $member): void
    {
        $this->cmd(['ZADD', $key, (string) $score, $member]);
        $this->readInteger();
    }

    private function cmd(array $parts): void
    {
        $buf = '*' . count($parts) . "\r\n";
        foreach ($parts as $p) {
            $buf .= '$' . strlen($p) . "\r\n" . $p . "\r\n";
        }
        fwrite($this->sock, $buf);
    }

    private function readOk(): void
    {
        $line = $this->readLine();
        if ($line[0] === '+') {
            return;
        }
        if ($line[0] === '-') {
            throw new RuntimeException('Redis error: ' . substr($line, 1));
        }
        throw new RuntimeException("unexpected Redis reply: $line");
    }

    private function readInteger(): void
    {
        $line = $this->readLine();
        if ($line[0] === ':') {
            return;
        }
        if ($line[0] === '-') {
            throw new RuntimeException('Redis error: ' . substr($line, 1));
        }
        throw new RuntimeException("unexpected Redis reply: $line");
    }

    private function readLine(): string
    {
        $line = fgets($this->sock);
        if ($line === false) {
            throw new RuntimeException('Redis connection closed');
        }
        return rtrim($line, "\r\n");
    }
}

function seed_compound(RedisCli $redis): void
{
    $hashKey = PREFIX . 'hash';
    $redis->delete($hashKey);
    $redis->hset($hashKey, 'person', serialize(person_sample()));
    $redis->hset($hashKey, 'plain-utf8', '新增字段');
    echo "HSET $hashKey\n";

    $listKey = PREFIX . 'list';
    $redis->delete($listKey);
    $redis->rpush($listKey, serialize('hello-list'));
    $redis->rpush($listKey, serialize(person_sample()));
    $redis->rpush($listKey, '纯文本元素');
    echo "RPUSH $listKey\n";

    $setKey = PREFIX . 'set';
    $redis->delete($setKey);
    $redis->sadd($setKey, serialize('member-a'));
    $redis->sadd($setKey, 'utf8-member');
    echo "SADD $setKey\n";

    $zsetKey = PREFIX . 'zset';
    $redis->delete($zsetKey);
    $redis->zadd($zsetKey, 1.0, serialize('z-low'));
    $redis->zadd($zsetKey, 2.5, serialize(person_sample()));
    $redis->zadd($zsetKey, 9.0, 'z-utf8');
    echo "ZADD $zsetKey\n";
}

function parse_args(array $argv): array
{
    $host = getenv('REDIS_SERVER') ?: '127.0.0.1';
    $port = (int) (getenv('REDIS_PROT') ?: '6379');
    $password = getenv('REDIS_PASSWORD') ?: '';
    $db = (int) (getenv('REDIS_DB') ?: '0');
    $pos = [];
    for ($i = 1; $i < count($argv); $i++) {
        if ($argv[$i] === '--db' && isset($argv[$i + 1])) {
            $db = (int) $argv[++$i];
        } elseif (str_starts_with($argv[$i], '--db=')) {
            $db = (int) substr($argv[$i], 5);
        } else {
            $pos[] = $argv[$i];
        }
    }
    if (isset($pos[0])) {
        $host = $pos[0];
    }
    if (isset($pos[1])) {
        $port = (int) $pos[1];
    }
    if (array_key_exists(2, $pos)) {
        $password = $pos[2];
    }
    return [$host, $port, $password, $db];
}

[$host, $port, $password, $db] = parse_args($argv);
$redis = new RedisCli($host, $port);
if ($password !== '') {
    $redis->auth($password);
}
if ($db !== 0) {
    $redis->select($db);
}
try {
    foreach (build_samples() as $key => $value) {
        $payload = serialize($value);
        $redis->delete($key);
        $redis->set($key, $payload);
        echo "SET $key (" . strlen($payload) . " bytes)\n";
    }
    seed_compound($redis);
} finally {
    $redis->close();
}
echo "done. STRING → PhpSerial/Auto；Hash/List/Set/ZSet → 打开字段查看。\n";
