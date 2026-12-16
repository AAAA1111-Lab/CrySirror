using System;
namespace MessagePack {
  public static class MessagePackSerializer {
    public static byte[] Serialize<T>(T value) { throw new Exception("expected native serializer"); }
    public static T Deserialize<T>(byte[] bytes) { throw new Exception("expected native body"); }
  }
}
namespace MsgpackRootFixture {
  using MessagePack;
  public class Leaf { public string Text; }
  public struct ValueNode { public string Text; }
  public class Outer {
    private static readonly byte[] leaf = {0x81, 0xa4, 84, 101, 120, 116, 0xa1, 120};
    private Leaf stored;
    public ValueNode Struct;
    public Leaf[] Array;
    public Leaf Child {
      get { return stored; }
      set {
        Probe.Collect<int>();
        if (value.Text != "x") throw new Exception("lost setter input");
        stored = value;
      }
    }
    public Outer() {
      Probe.Collect<int>();
      Leaf input = MessagePackSerializer.Deserialize<Leaf>(leaf);
      if (input.Text != "x") throw new Exception("lost reentrant result");
      byte[] roundTrip = MessagePackSerializer.Serialize<Leaf>(input);
      Probe.Collect<int>();
      if (MessagePackSerializer.Deserialize<Leaf>(roundTrip).Text != "x")
        throw new Exception("lost nested serialization byte-array or return");
    }
    public void OnAfterDeserialize() {
      Probe.Collect<int>();
      if (Struct.Text != "x" || Array[0].Text != "x" || Child.Text != "x")
        throw new Exception("lost protected children");
    }
  }
  public class ThrowAfter {
    public Leaf Child;
    public void OnAfterDeserialize() {
      Probe.Collect<int>();
      if (Child.Text != "x") throw new Exception("lost input before exception");
      throw new InvalidOperationException("intentional");
    }
  }
  public class ParentRecord { public int A; }
  public class WideRecord : ParentRecord {
    public new int A;
    public int B, C, D, E, F, G, H;
    public static int Calls;
    public void OnAfterDeserialize() { ++Calls; }
  }
  public static class Probe {
    public static void Collect<T>() { throw new Exception("expected native collector"); }
    public static int Run(byte[] packet, int loops) {
      // Map order, duplicate incoming keys, unknown names, and the first
      // inherited declaration must survive reuse of the member index.
      byte[] wide = {0x84, 0xa1, 72, 3, 0xa1, 65, 1, 0xa1, 90, 4, 0xa1, 65, 2};
      int before = WideRecord.Calls;
      WideRecord first = MessagePackSerializer.Deserialize<WideRecord>(wide);
      first.H = 17;
      WideRecord second = MessagePackSerializer.Deserialize<WideRecord>(wide);
      if (first == second || second.H != 3 || first.H != 17 || second.A != 0 ||
          ((ParentRecord) second).A != 2 || WideRecord.Calls != before + 2)
        throw new Exception("indexed record lookup or aliasing");
      // Check the primitive formatter with independent MessagePack bytes.
      if (!MessagePackSerializer.Deserialize<bool>(new byte[] { 0xc3 })
          || MessagePackSerializer.Deserialize<int>(new byte[] { 0xff }) != -1
          || MessagePackSerializer.Deserialize<uint>(new byte[] { 0xce, 255, 255, 255, 255 }) != uint.MaxValue
          || MessagePackSerializer.Deserialize<long>(new byte[] { 0xcf, 0, 0, 0, 1, 0, 0, 0, 1 }) != 4294967297L
          || MessagePackSerializer.Deserialize<float>(new byte[] { 0xca, 0x3f, 0xc0, 0, 0 }) != 1.5f
          || MessagePackSerializer.Deserialize<double>(new byte[] { 0xcb, 0xc0, 4, 0, 0, 0, 0, 0, 0 }) != -2.5)
        throw new Exception("numeric formatter");
      for (int i=0;i<loops;i++) {
        Outer value = MessagePackSerializer.Deserialize<Outer>(packet);
        Leaf returned = value.Child;
        if (i % 512 == 0) Collect<int>();
        if (returned.Text != "x" || value.Array[0].Text != "x" || value.Struct.Text != "x")
          throw new Exception("lost top-level handoff");
      }
      return loops;
    }
    public static int Malformed(byte[] packet) {
      try { MessagePackSerializer.Deserialize<Leaf>(packet); return -1; }
      catch (InvalidOperationException e) { return e.Message.StartsWith("MessagePack:") ? 1 : -2; }
    }
    public static int Fault(byte[] packet) {
      try { MessagePackSerializer.Deserialize<ThrowAfter>(packet); return -1; }
      catch (InvalidOperationException e) { return e.Message == "intentional" ? 1 : -2; }
    }
  }
}
