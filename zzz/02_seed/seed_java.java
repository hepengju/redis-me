import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.IOException;
import java.io.ObjectOutputStream;
import java.io.OutputStream;
import java.io.Serializable;
import java.math.BigDecimal;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.EnumMap;
import java.util.Hashtable;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Properties;
import java.util.SequencedCollection;
import java.util.SequencedMap;
import java.util.SequencedSet;
import java.util.concurrent.ConcurrentHashMap;

/**
 * 向 Redis 写入 JDK 序列化代表键，供 RedisME「JdkSerial」查看。
 *
 * <p>需 JDK 16+（record）；sealed / SequencedCollection 分别自 17 / 21。推荐 JDK 25。 键前缀 {@code
 * RedisME:enc:java:}。Person 整合对象一次覆盖嵌套、集合、时间和空值。
 *
 * <pre>
 *   javac -encoding UTF-8 seed_java.java
 *   java seed_java
 *   java seed_java 127.0.0.1 16379 &lt;password&gt; --db 0
 * </pre>
 */
public class seed_java {

  private static final String PREFIX = "RedisME:enc:java:";

  public static void main(String[] args) throws Exception {
    Conn conn = Conn.parse(args);
    try (RedisCli redis = new RedisCli(conn.host, conn.port)) {
      if (conn.password != null && !conn.password.isEmpty()) {
        redis.auth(conn.password);
      }
      if (conn.db != 0) {
        redis.select(conn.db);
      }
      Map<String, Object> samples = buildSamples();
      for (Map.Entry<String, Object> e : samples.entrySet()) {
        byte[] payload = javaSerialize(e.getValue());
        redis.del(e.getKey());
        redis.set(e.getKey(), payload);
        System.out.printf("SET %s (%d bytes)%n", e.getKey(), payload.length);
      }
      seedCompound(redis);
    }
    System.out.println("done. STRING → JdkSerial；Hash/List/Set/ZSet 打开字段查看。");
  }

  /** 代表标量 + Person 整合 + Java 16/17/21 起的 record / sealed / sequenced */
  static Map<String, Object> buildSamples() {
    Map<String, Object> m = new LinkedHashMap<>();
    m.put(PREFIX + "string", "hello-javaserial");
    m.put(PREFIX + "integer", Integer.valueOf(42));
    m.put(PREFIX + "localdate", LocalDate.of(2024, 6, 1));
    m.put(PREFIX + "person", personSample());

    // Java 16+ record
    m.put(PREFIX + "record-point", new DemoPoint(3, 4));
    m.put(PREFIX + "record-person", new DemoPerson("Bob", 20, new DemoPoint(1, 2)));

    // Java 17+ sealed
    m.put(PREFIX + "sealed-circle", new Circle(2.5));
    m.put(PREFIX + "sealed-rect", new Rect(3, 4));

    // Java 9+ 不可变工厂；Java 21+ 实现 Sequenced* 接口
    m.put(PREFIX + "list-of", List.of("a", "b", "中文"));
    m.put(PREFIX + "map-of", Map.of("k1", "v1", "n", 7));
    SequencedCollection<String> seqList = new ArrayList<>(List.of("first", "mid", "last"));
    m.put(PREFIX + "sequenced-list", seqList);
    SequencedSet<String> seqSet = new LinkedHashSet<>(List.of("s1", "s2", "s3"));
    m.put(PREFIX + "sequenced-set", seqSet);
    SequencedMap<String, Integer> seqMap = new LinkedHashMap<>();
    seqMap.put("one", 1);
    seqMap.put("two", 2);
    m.put(PREFIX + "sequenced-map", seqMap);
    ArrayDeque<String> deque = new ArrayDeque<>();
    deque.add("d1");
    deque.add("d2");
    m.put(PREFIX + "sequenced-deque", deque);

    m.put(PREFIX + "enum", DemoRole.ADMIN);

    Hashtable<String, String> table = new Hashtable<>();
    table.put("host", "127.0.0.1");
    table.put("name", "验收");
    m.put(PREFIX + "hashtable", table);

    Properties props = new Properties();
    props.setProperty("redis_version", "8.10.0");
    props.setProperty("role", "master");
    m.put(PREFIX + "properties", props);

    EnumMap<DemoRole, String> roles = new EnumMap<>(DemoRole.class);
    roles.put(DemoRole.ADMIN, "管理员");
    roles.put(DemoRole.USER, "用户");
    m.put(PREFIX + "enum-map", roles);

    ConcurrentHashMap<String, Integer> concurrent = new ConcurrentHashMap<>();
    concurrent.put("level", 3);
    concurrent.put("year", 2026);
    m.put(PREFIX + "concurrent-map", concurrent);
    return m;
  }

  static Person personSample() {
    Person p = new Person();
    p.id = 1001;
    p.name = "张三";
    p.active = true;
    p.score = new BigDecimal("98.5");
    p.birthday = LocalDate.of(1990, 1, 15);
    p.createdAt = LocalDateTime.of(2024, 6, 1, 10, 0, 0);
    p.role = DemoRole.ADMIN;
    p.address = new Address("北京", "100000");
    p.tags = new ArrayList<>(List.of("redis", "qa"));
    p.attrs = new LinkedHashMap<>();
    p.attrs.put("level", 3);
    p.payload = new byte[] {'a', 'b', 'c', 0, (byte) 0xff};
    p.nickname = null;
    return p;
  }

  static void seedCompound(RedisCli redis) throws IOException {
    String hashKey = PREFIX + "hash";
    redis.del(hashKey);
    redis.hset(hashKey, "person", javaSerialize(personSample()));
    redis.hset(hashKey, "record", javaSerialize(new DemoPoint(3, 4)));
    redis.hset(hashKey, "plain-utf8", "新增字段".getBytes(StandardCharsets.UTF_8));
    System.out.printf("HSET %s%n", hashKey);

    String listKey = PREFIX + "list";
    redis.del(listKey);
    redis.rpush(listKey, javaSerialize("hello-list"));
    redis.rpush(listKey, javaSerialize(personSample()));
    redis.rpush(listKey, "纯文本元素".getBytes(StandardCharsets.UTF_8));
    System.out.printf("RPUSH %s%n", listKey);

    String setKey = PREFIX + "set";
    redis.del(setKey);
    redis.sadd(setKey, javaSerialize("member-a"));
    redis.sadd(setKey, "utf8-member".getBytes(StandardCharsets.UTF_8));
    System.out.printf("SADD %s%n", setKey);

    String zsetKey = PREFIX + "zset";
    redis.del(zsetKey);
    redis.zadd(zsetKey, 1.0, javaSerialize("z-low"));
    redis.zadd(zsetKey, 2.5, javaSerialize(personSample()));
    redis.zadd(zsetKey, 9.0, "z-utf8".getBytes(StandardCharsets.UTF_8));
    System.out.printf("ZADD %s%n", zsetKey);
  }

  static byte[] javaSerialize(Object obj) throws IOException {
    ByteArrayOutputStream bos = new ByteArrayOutputStream();
    try (ObjectOutputStream oos = new ObjectOutputStream(bos)) {
      oos.writeObject(obj);
    }
    return bos.toByteArray();
  }

  public enum DemoRole {
    ADMIN,
    USER,
    GUEST
  }

  public record DemoPoint(int x, int y) implements Serializable {}

  public record DemoPerson(String name, int age, DemoPoint home) implements Serializable {}

  /** Java 17 sealed：序列化具体子类实例 */
  public sealed interface Shape extends Serializable permits Circle, Rect {}

  public record Circle(double radius) implements Shape {}

  public record Rect(int w, int h) implements Shape {}

  public static class Address implements Serializable {
    private static final long serialVersionUID = 1L;
    public String city;
    public String zip;

    public Address() {}

    public Address(String city, String zip) {
      this.city = city;
      this.zip = zip;
    }
  }

  /** 整合对象：标量 / 时间 / 枚举 / 嵌套 / 集合 / bytes / null */
  public static class Person implements Serializable {
    private static final long serialVersionUID = 1L;
    public int id;
    public String name;
    public boolean active;
    public BigDecimal score;
    public LocalDate birthday;
    public LocalDateTime createdAt;
    public DemoRole role;
    public Address address;
    public List<String> tags;
    public Map<String, Integer> attrs;
    public byte[] payload;
    public String nickname;
  }

  static final class Conn {
    final String host;
    final int port;
    final String password;
    final int db;

    Conn(String host, int port, String password, int db) {
      this.host = host;
      this.port = port;
      this.password = password;
      this.db = db;
    }

    static Conn parse(String[] args) {
      String host = envOr("REDIS_SERVER", "127.0.0.1");
      int port = Integer.parseInt(envOr("REDIS_PROT", "6379"));
      String password = envOr("REDIS_PASSWORD", "");
      int db = Integer.parseInt(envOr("REDIS_DB", "0"));
      List<String> pos = new ArrayList<>();
      for (int i = 0; i < args.length; i++) {
        if ("--db".equals(args[i]) && i + 1 < args.length) {
          db = Integer.parseInt(args[++i]);
        } else if (args[i].startsWith("--db=")) {
          db = Integer.parseInt(args[i].substring(5));
        } else {
          pos.add(args[i]);
        }
      }
      if (pos.size() > 0) host = pos.get(0);
      if (pos.size() > 1) port = Integer.parseInt(pos.get(1));
      if (pos.size() > 2) password = pos.get(2);
      return new Conn(host, port, password, db);
    }

    static String envOr(String name, String def) {
      String v = System.getenv(name);
      return (v == null || v.isEmpty()) ? def : v;
    }
  }

  static final class RedisCli implements AutoCloseable {
    private final Socket socket;
    private final OutputStream out;
    private final DataInputStream in;

    RedisCli(String host, int port) throws IOException {
      socket = new Socket(host, port);
      out = socket.getOutputStream();
      in = new DataInputStream(socket.getInputStream());
    }

    void auth(String password) throws IOException {
      writeCommand("AUTH", password.getBytes(StandardCharsets.UTF_8));
      readOk();
    }

    void select(int db) throws IOException {
      writeCommand("SELECT", Integer.toString(db).getBytes(StandardCharsets.US_ASCII));
      readOk();
    }

    void set(String key, byte[] value) throws IOException {
      writeCommand("SET", key.getBytes(StandardCharsets.UTF_8), value);
      readOk();
    }

    void del(String key) throws IOException {
      writeCommand("DEL", key.getBytes(StandardCharsets.UTF_8));
      readInteger();
    }

    void hset(String key, String field, byte[] value) throws IOException {
      writeCommand(
          "HSET",
          key.getBytes(StandardCharsets.UTF_8),
          field.getBytes(StandardCharsets.UTF_8),
          value);
      readInteger();
    }

    void rpush(String key, byte[] value) throws IOException {
      writeCommand("RPUSH", key.getBytes(StandardCharsets.UTF_8), value);
      readInteger();
    }

    void sadd(String key, byte[] member) throws IOException {
      writeCommand("SADD", key.getBytes(StandardCharsets.UTF_8), member);
      readInteger();
    }

    void zadd(String key, double score, byte[] member) throws IOException {
      writeCommand(
          "ZADD",
          key.getBytes(StandardCharsets.UTF_8),
          Double.toString(score).getBytes(StandardCharsets.US_ASCII),
          member);
      readInteger();
    }

    private void writeCommand(String cmd, byte[]... args) throws IOException {
      out.write(('*' + Integer.toString(1 + args.length) + "\r\n").getBytes(StandardCharsets.US_ASCII));
      writeBulk(cmd.getBytes(StandardCharsets.US_ASCII));
      for (byte[] arg : args) {
        writeBulk(arg);
      }
      out.flush();
    }

    private void writeBulk(byte[] data) throws IOException {
      out.write(('$' + Integer.toString(data.length) + "\r\n").getBytes(StandardCharsets.US_ASCII));
      out.write(data);
      out.write(new byte[] {'\r', '\n'});
    }

    private void readOk() throws IOException {
      String line = readLine();
      if (line.startsWith("+")) {
        return;
      }
      if (line.startsWith("-")) {
        throw new IOException("Redis error: " + line.substring(1));
      }
      throw new IOException("unexpected Redis reply: " + line);
    }

    private void readInteger() throws IOException {
      String line = readLine();
      if (line.startsWith(":")) {
        return;
      }
      if (line.startsWith("-")) {
        throw new IOException("Redis error: " + line.substring(1));
      }
      throw new IOException("unexpected Redis reply: " + line);
    }

    private String readLine() throws IOException {
      ByteArrayOutputStream buf = new ByteArrayOutputStream();
      int prev = -1;
      while (true) {
        int b = in.read();
        if (b < 0) {
          throw new IOException("Redis connection closed");
        }
        if (prev == '\r' && b == '\n') {
          break;
        }
        if (prev >= 0 && prev != '\r') {
          buf.write(prev);
        } else if (prev == '\r' && b != '\n') {
          buf.write('\r');
        }
        prev = b;
      }
      return buf.toString(StandardCharsets.UTF_8);
    }

    @Override
    public void close() throws IOException {
      socket.close();
    }
  }
}
