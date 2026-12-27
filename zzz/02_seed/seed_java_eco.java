import com.alibaba.fastjson2.JSON;
import com.caucho.hessian.io.Hessian2Output;
import com.esotericsoftware.kryo.Kryo;
import com.esotericsoftware.kryo.io.Output;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.fasterxml.jackson.databind.ObjectMapper.DefaultTyping;
import com.fasterxml.jackson.databind.json.JsonMapper;
import com.fasterxml.jackson.dataformat.cbor.databind.CBORMapper;
import com.fasterxml.jackson.dataformat.smile.databind.SmileMapper;
import io.protostuff.LinkedBuffer;
import io.protostuff.ProtostuffIOUtil;
import io.protostuff.Schema;
import io.protostuff.runtime.RuntimeSchema;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.io.Serializable;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import org.msgpack.jackson.dataformat.MessagePackFactory;

/**
 * Java 生态常见序列化代表键。RedisME 内置目前只认 JdkSerial，其余打开后多半是 Hex 或 UTF-8 JSON，
 * 方便对照现况，也给以后的自定义编码留样例。
 *
 * <p>键前缀 {@code RedisME:enc:javaeco:}。每种一条 Person 整合对象。
 */
public class seed_java_eco {

  private static final String PREFIX = "RedisME:enc:javaeco:";

  public static void main(String[] args) throws Exception {
    Conn conn = Conn.parse(args);
    EcoPerson person = person();
    try (RedisCli redis = new RedisCli(conn.host, conn.port)) {
      if (conn.password != null && !conn.password.isEmpty()) {
        redis.auth(conn.password);
      }
      if (conn.db != 0) {
        redis.select(conn.db);
      }
      writeOne(redis, "jackson-json", "Jackson JSON", () -> json().writeValueAsBytes(person));
      writeOne(redis, "jackson-typed", "Jackson DefaultTyping（Spring 缓存常见）", () -> typed().writeValueAsBytes(person));
      writeOne(redis, "jackson-smile", "Jackson Smile", () -> new SmileMapper().writeValueAsBytes(person));
      writeOne(redis, "jackson-cbor", "Jackson CBOR", () -> new CBORMapper().writeValueAsBytes(person));
      writeOne(
          redis,
          "jackson-msgpack",
          "Jackson MsgPack",
          () -> new ObjectMapper(new MessagePackFactory()).writeValueAsBytes(person));
      writeOne(redis, "fastjson2", "Fastjson2", () -> JSON.toJSONBytes(person));
      writeOne(
          redis,
          "gson",
          "Gson",
          () -> new com.google.gson.Gson().toJson(person).getBytes(StandardCharsets.UTF_8));
      writeOne(redis, "hessian2", "Hessian2", () -> hessian(person));
      writeOne(redis, "kryo5", "Kryo5", () -> kryo(person));
      writeOne(
          redis,
          "fst",
          "FST",
          () -> org.nustaq.serialization.FSTConfiguration.createDefaultConfiguration().asByteArray(person));
      writeOne(redis, "protostuff", "Protostuff Runtime", () -> protostuff(person));
      seedCompound(redis, person);
    }
    System.out.println("done. javaeco STRING / Hash / List 键已写入。");
  }

  static void seedCompound(RedisCli redis, EcoPerson person) {
    writeOneBytes(redis, PREFIX + "hash", "Hash 混排", () -> {
      byte[] payload = json().writeValueAsBytes(person);
      redis.del(PREFIX + "hash");
      redis.hset(PREFIX + "hash", "jackson-json", payload);
      redis.hset(PREFIX + "hash", "plain-utf8", "新增字段".getBytes(StandardCharsets.UTF_8));
      return payload;
    });
    writeOneBytes(redis, PREFIX + "list", "List 混排", () -> {
      byte[] payload = hessian(person);
      redis.del(PREFIX + "list");
      redis.rpush(PREFIX + "list", payload);
      redis.rpush(PREFIX + "list", "纯文本元素".getBytes(StandardCharsets.UTF_8));
      return payload;
    });
  }

  static void writeOneBytes(RedisCli redis, String key, String note, Bytes encoder) {
    try {
      byte[] payload = encoder.get();
      System.out.printf("SET %s (%d bytes)  # %s%n", key, payload.length, note);
    } catch (Throwable e) {
      System.out.println("skip " + key + ": " + e);
    }
  }

  @FunctionalInterface
  interface Bytes {
    byte[] get() throws Throwable;
  }

  static void writeOne(RedisCli redis, String name, String note, Bytes encoder) {
    try {
      put(redis, name, note, encoder.get());
    } catch (Throwable e) {
      System.out.println("skip " + name + ": " + e);
    }
  }

  static void put(RedisCli redis, String name, String note, byte[] payload) throws IOException {
    String key = PREFIX + name;
    redis.del(key);
    redis.set(key, payload);
    System.out.printf("SET %s (%d bytes)  # %s%n", key, payload.length, note);
  }

  static ObjectMapper json() {
    return JsonMapper.builder().build();
  }

  static ObjectMapper typed() {
    ObjectMapper om = json();
    om.activateDefaultTyping(om.getPolymorphicTypeValidator(), DefaultTyping.NON_FINAL);
    return om;
  }

  static byte[] hessian(Object value) throws IOException {
    ByteArrayOutputStream bos = new ByteArrayOutputStream();
    Hessian2Output out = new Hessian2Output(bos);
    out.writeObject(value);
    out.close();
    return bos.toByteArray();
  }

  static byte[] kryo(Object value) {
    Kryo kryo = new Kryo();
    kryo.setRegistrationRequired(false);
    ByteArrayOutputStream bos = new ByteArrayOutputStream();
    Output output = new Output(bos);
    kryo.writeClassAndObject(output, value);
    output.close();
    return bos.toByteArray();
  }

  static byte[] protostuff(EcoPerson person) {
    Schema<EcoPerson> schema = RuntimeSchema.getSchema(EcoPerson.class);
    LinkedBuffer buffer = LinkedBuffer.allocate();
    try {
      return ProtostuffIOUtil.toByteArray(person, schema, buffer);
    } finally {
      buffer.clear();
    }
  }

  static EcoPerson person() {
    EcoPerson p = new EcoPerson();
    p.id = 1001;
    p.name = "张三";
    p.active = true;
    p.score = 98.5;
    p.city = "北京";
    p.tags = new ArrayList<>(List.of("redis", "qa", "java"));
    p.attrs = new LinkedHashMap<>();
    p.attrs.put("level", 3);
    p.attrs.put("year", 2026);
    p.nickname = null;
    return p;
  }

  /** 给 Hessian / Kryo / FST / Protostuff / Jackson 共用的整合对象 */
  public static class EcoPerson implements Serializable {
    private static final long serialVersionUID = 1L;
    public int id;
    public String name;
    public boolean active;
    public double score;
    public String city;
    public List<String> tags;
    public Map<String, Integer> attrs;
    public String nickname;

    public int getId() {
      return id;
    }

    public void setId(int id) {
      this.id = id;
    }

    public String getName() {
      return name;
    }

    public void setName(String name) {
      this.name = name;
    }

    public boolean isActive() {
      return active;
    }

    public void setActive(boolean active) {
      this.active = active;
    }

    public double getScore() {
      return score;
    }

    public void setScore(double score) {
      this.score = score;
    }

    public String getCity() {
      return city;
    }

    public void setCity(String city) {
      this.city = city;
    }

    public List<String> getTags() {
      return tags;
    }

    public void setTags(List<String> tags) {
      this.tags = tags;
    }

    public Map<String, Integer> getAttrs() {
      return attrs;
    }

    public void setAttrs(Map<String, Integer> attrs) {
      this.attrs = attrs;
    }

    public String getNickname() {
      return nickname;
    }

    public void setNickname(String nickname) {
      this.nickname = nickname;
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
      if (!pos.isEmpty()) host = pos.get(0);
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

    private void writeCommand(String cmd, byte[]... args) throws IOException {
      out.write(("*" + (1 + args.length) + "\r\n").getBytes(StandardCharsets.US_ASCII));
      writeBulk(cmd.getBytes(StandardCharsets.US_ASCII));
      for (byte[] arg : args) writeBulk(arg);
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
