// SPDX-License-Identifier: MPL-2.0
using System;
using System.IO;
using System.Runtime.Serialization.Formatters.Binary;

public static class FormatterSequence {
    public static int Main() {
        var f = new BinaryFormatter();
        var s = new MemoryStream();
        var text = new string('界', 60);
        s.WriteByte(0x12);
        f.Serialize(s, new byte[] { 1, 127, 255 });
        long split = s.Position;
        f.Serialize(s, text);
        long end = s.Position;
        s.WriteByte(0x34);
        if (split != 32 || end != 237) return 1;
        s.Position = 1;
        var bytes = (byte[])f.Deserialize(s);
        if (bytes.Length != 3 || bytes[0] != 1 || bytes[1] != 127 || bytes[2] != 255) return 2;
        if (s.Position != split) return 3;
        if ((string)f.Deserialize(s) != text) return 4;
        if (s.Position != end || s.ReadByte() != 0x34) return 5;
        try { f.Serialize(s, null); return 6; }
        catch (ArgumentNullException) { }
        var large = new byte[65539];
        large[65535] = 9;
        large[65538] = 11;
        s = new MemoryStream();
        f.Serialize(s, large);
        f.Serialize(s, "");
        s.Position = 0;
        var back = (byte[])f.Deserialize(s);
        if (back.Length != 65539 || back[65535] != 9 || back[65538] != 11) return 7;
        if ((string)f.Deserialize(s) != "" || s.Position != s.Length) return 8;
        s.SetLength(s.Length - 1);
        s.Position = 0;
        f.Deserialize(s);
        try { f.Deserialize(s); return 9; }
        catch (System.Runtime.Serialization.SerializationException) { }
        return 0;
    }
}
