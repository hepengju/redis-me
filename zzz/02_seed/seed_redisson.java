import io.netty.buffer.ByteBuf;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.IOException;
import java.math.BigDecimal;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.zip.GZIPOutputStream;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import org.redisson.client.protocol.Decoder;
import org.redisson.client.protocol.Encoder;
import org.redisson.codec.Kryo5Codec;

/**
 * 向 Redis 写入 Redisson 代表键。Kryo5 / Marshalling 都没有 JDK 魔数，内置 Auto 落到 Hex，
 * 需自定义编码勾选 Auto。
 *
 * <p>Person 用 LinkedHashMap 整合字段，避免依赖业务 classes。缺 MarshallingCodec 时只写 Kryo5。
 */
public class seed_redisson {

  public static void main(String[] args) throws Exception {
    Conn conn = Conn.parse(args);
    try (RedisCli redis = new RedisCli(conn.host, conn.port)) {
      if (conn.password != null && !conn.password.isEmpty()) {
        redis.auth(conn.password);
      }
      if (conn.db != 0) {
        redis.select(conn.db);
      }
      Kryo5Codec kryo = new Kryo5Codec();
      int kryoCount = seedBatch(redis, "RedisME:enc:redisson:kryo5:", kryo.getValueEncoder());
      int marshallingCount = 0;
      try {
        Class<?> type = Class.forName("org.redisson.codec.MarshallingCodec");
        Object codec = type.getDeclaredConstructor().newInstance();
        Encoder encoder = (Encoder) type.getMethod("getValueEncoder").invoke(codec);
        marshallingCount = seedBatch(redis, "RedisME:enc:redisson:marshalling:", encoder);
      } catch (ClassNotFoundException e) {
        System.out.println("skip marshalling: classpath 无 MarshallingCodec");
      }
      System.out.printf("done. kryo5 %d, marshalling %d%n", kryoCount, marshallingCount);
    }
  }

  static int seedBatch(RedisCli redis, String prefix, Encoder encoder) throws Exception {
    int ok = 0;
    for (Map.Entry<String, Object> e : buildSamples(prefix).entrySet()) {
      byte[] payload = encode(encoder, e.getValue());
      redis.del(e.getKey());
      redis.set(e.getKey(), payload);
      ok++;
      System.out.printf("SET %s (%d bytes)%n", e.getKey(), payload.length);
    }
    seedCompound(redis, prefix, encoder);
    seedGzipPerson(redis, prefix, encoder);
    redis.del(prefix + "plain-utf8");
    redis.set(prefix + "plain-utf8", "plain-utf8-hello".getBytes(StandardCharsets.UTF_8));
    redis.del(prefix + "not-redisson");
    redis.set(prefix + "not-redisson", new byte[] {(byte) 0xde, (byte) 0xad, 0x00, 0x01});
    return ok;
  }

  static Map<String, Object> buildSamples(String prefix) {
    Map<String, Object> m = new LinkedHashMap<>();
    m.put(prefix + "string", "hello-redisson");
    m.put(prefix + "integer", Integer.valueOf(42));
    m.put(prefix + "person", personSample());
    m.put(prefix + "nested", nestedSample());
    return m;
  }

  /** 整合对象：不依赖自定义类，界面按 Map 展开即可 */
  static Map<String, Object> personSample() {
    Map<String, Object> p = new LinkedHashMap<>();
    p.put("id", 1001);
    p.put("name", "张三");
    p.put("active", Boolean.TRUE);
    p.put("score", new BigDecimal("98.5"));
    p.put("birthday", LocalDate.of(1990, 1, 15));
    p.put("createdAt", LocalDateTime.of(2024, 6, 1, 10, 0, 0));
    p.put("role", "admin");
    Map<String, Object> addr = new LinkedHashMap<>();
    addr.put("city", "北京");
    addr.put("zip", "100000");
    p.put("address", addr);
    p.put("tags", new ArrayList<>(List.of("redis", "qa")));
    p.put("nickname", null);
    p.put("payload", new byte[] {'a', 'b', 0, (byte) 0xff});
    return p;
  }

  static Map<String, Object> nestedSample() {
    Map<String, Object> nested = new LinkedHashMap<>();
    nested.put("owner", personSample());
    nested.put("tags", new ArrayList<>(List.of("red", "blue")));
    return nested;
  }

  static void seedCompound(RedisCli redis, String prefix, Encoder encoder) throws Exception {
    byte[] personBytes = encode(encoder, personSample());
    String hashKey = prefix + "hash";
    redis.del(hashKey);
    redis.hset(hashKey, "person", personBytes);
    redis.hset(hashKey, "plain-utf8", "新增字段".getBytes(StandardCharsets.UTF_8));

    String listKey = prefix + "list";
    redis.del(listKey);
    redis.rpush(listKey, encode(encoder, "hello-list"));
    redis.rpush(listKey, personBytes);
    redis.rpush(listKey, "纯文本元素".getBytes(StandardCharsets.UTF_8));
    System.out.printf("compound %s hash/list%n", prefix);
  }

  /** Gzip 包一层 Person：Auto 剥壳后落到 Hex，自定义编码可试出 Gzip · Redisson */
  static void seedGzipPerson(RedisCli redis, String prefix, Encoder encoder) throws Exception {
    String codec = prefix.contains("marshalling") ? "marshalling" : "kryo5";
    String key = "RedisME:enc:gzip:redisson-" + codec;
    byte[] payload = gzip(encode(encoder, personSample()));
    redis.del(key);
    redis.set(key, payload);
    System.out.printf("SET %s (%d bytes) gzip+%s%n", key, payload.length, codec);
  }

  static byte[] gzip(byte[] raw) throws IOException {
    ByteArrayOutputStream bos = new ByteArrayOutputStream();
    try (GZIPOutputStream gz = new GZIPOutputStream(bos)) {
      gz.write(raw);
    }
    return bos.toByteArray();
  }

  static byte[] encode(Encoder encoder, Object value) throws IOException {
    ByteBuf buf = encoder.encode(value);
    try {
      byte[] out = new byte[buf.readableBytes()];
      buf.getBytes(buf.readerIndex(), out);
      return out;
    } finally {
      if (buf.refCnt() > 0) {
        buf.release();
      }
    }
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
    private final java.io.OutputStream out;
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

    private void writeCommand(String cmd, byte[]... args) throws IOException {
      out.write(("*" + (1 + args.length) + "\r\n").getBytes(StandardCharsets.US_ASCII));
      writeBulk(cmd.getBytes(StandardCharsets.US_ASCII));
      for (byte[] arg : args) {
        writeBulk(arg);
      }
      out.flush();
    }

    private void writeBulk(byte[] data) throws IOException {
      out.write(("$" + data.length + "\r\n").getBytes(StandardCharsets.US_ASCII));
      out.write(data);
      out.write(new byte[] {'\r', '\n'});
    }

    private void readOk() throws IOException {
      String line = readLine();
      if (line.startsWith("+")) return;
      if (line.startsWith("-")) throw new IOException("Redis error: " + line.substring(1));
      throw new IOException("unexpected Redis reply: " + line);
    }

    private void readInteger() throws IOException {
      String line = readLine();
      if (line.startsWith(":")) return;
      if (line.startsWith("-")) throw new IOException("Redis error: " + line.substring(1));
      throw new IOException("unexpected Redis reply: " + line);
    }

    private String readLine() throws IOException {
      ByteArrayOutputStream buf = new ByteArrayOutputStream();
      int prev = -1;
      while (true) {
        int b = in.read();
        if (b < 0) throw new IOException("Redis connection closed");
        if (prev == '\r' && b == '\n') break;
        if (prev >= 0 && prev != '\r') buf.write(prev);
        else if (prev == '\r' && b != '\n') buf.write('\r');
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
