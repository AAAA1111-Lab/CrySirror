// SPDX-License-Identifier: MPL-2.0
using System;
using System.IO;

public static class StreamReadExactly {
#if MONO_PROFILE
    public static int Main() { return Segments(); }
#else
    static int Invalid(Stream s, byte[] b, int offset, int count, string name) {
        try { s.ReadExactly(b, offset, count); return 1; }
        catch (ArgumentNullException ex) { return b == null && ex.ParamName == name ? 0 : 2; }
        catch (ArgumentOutOfRangeException ex) { return b != null && ex.ParamName == name ? 0 : 3; }
    }

    public static int Main(string[] args) {
        int result = Memory();
        return result == 0 && args.Length == 1 ? FileTransfers(args[0]) : result;
    }

    public static int FileTransfers(string path) {
        var file = new FileStream(path, FileMode.CreateNew, FileAccess.ReadWrite, FileShare.None);
        try {
            var data = new byte[] { 99, 3, 0, 253, 17, 88 };
            file.Write(new ReadOnlySpan<byte>(data, 1, 4));
            if (file.Position != 4 || file.Length != 4) return 44;
            file.Position = 1;
            var buffer = new byte[] { 7, 7, 7, 7, 7, 7 };
            var slice = new Span<byte>(buffer, 1, 4);
            if (file.ReadAtLeast(slice, 4, false) != 3 || file.Position != 4) return 45;
            if (buffer[0] != 7 || buffer[1] != 0 || buffer[2] != 253 ||
                buffer[3] != 17 || buffer[4] != 7 || buffer[5] != 7) return 46;
            file.Position = 2;
            try { file.ReadExactly(slice); return 47; }
            catch (EndOfStreamException) {
                if (file.Position != 4 || buffer[1] != 253 || buffer[2] != 17) return 48;
            }
            file.Position = 0;
            if (file.Read(slice) != 4 || buffer[1] != 3 || buffer[4] != 17) return 49;
            return 0;
        } finally {
            file.Dispose();
        }
    }

    public static int Memory() {
        var a = new byte[] { 99, 1, 2, 3, 4, 88 };
        var s = new MemoryStream(a, 1, 4, true, true);
        var b = new byte[] { 9, 9, 9, 9, 9 };
        if (Invalid(s, null, 0, 1, "buffer") != 0) return 1;
        if (Invalid(s, b, -1, 1, "offset") != 0) return 2;
        if (Invalid(s, b, 6, 0, "count") != 0) return 3;
        if (Invalid(s, b, 2, 4, "count") != 0) return 4;
        if (Invalid(s, b, 0, -1, "count") != 0) return 5;
        if (s.Position != 0) return 6;
        s.ReadExactly(b, 1, 3);
        if (b[0] != 9 || b[1] != 1 || b[2] != 2 || b[3] != 3 || b[4] != 9 || s.Position != 3) return 7;
        try { s.ReadExactly(b, 2, 2); return 8; }
        catch (EndOfStreamException) { }
        if (s.Position != 4 || b[2] != 4 || b[3] != 3) return 9;
        s.ReadExactly(b, 5, 0);
        s.Position = 0;
        s.ReadExactly(a, 2, 4);
        if (a[1] != 1 || a[2] != 1 || a[5] != 4 || s.ToArray()[3] != 3) return 10;
        var grow = new MemoryStream(3);
        grow.Write(a, 0, 3);
        var old = grow.GetBuffer();
        grow.SetLength(1);
        grow.SetLength(2);
        if (old[0] != 99 || old[1] != 0) return 11;
        grow.Position = 70000;
        grow.WriteByte(255);
        if (old == grow.GetBuffer() || grow.Length != 70001) return 12;
        var copy = grow.ToArray();
        if (copy.Length != 70001 || copy[0] != 99 || copy[2] != 0 || copy[69999] != 0 || copy[70000] != 255) return 13;
        Array.Reverse(copy, 1, 70000);
        if (copy[0] != 99 || copy[1] != 255 || copy[70000] != 0 || grow.GetBuffer()[1] != 0) return 14;
        var grid = new int[301,201];
        grid[300,200] = 33;
        if (grid[300,200] != 33 || grid[300,199] != 0) return 15;
        // The overlap crosses the internal block boundary. Copying one block
        // at a time would clobber byte 65536 before it was consumed.
        var overlap = new byte[65539];
        overlap[65535] = 17;
        overlap[65536] = 23;
        var alias = new MemoryStream(overlap);
        alias.ReadExactly(overlap, 1, 65538);
        if (overlap[65536] != 17 || overlap[65537] != 23 || alias.Position != 65538) return 16;
        var destination = new byte[65540];
        alias.Position = 0;
        alias.ReadExactly(destination, 1, 65539);
        if (destination[65537] != 17 || destination[65538] != 23) return 17;
        int span = SpanTransfers();
        if (span != 0) return span;
        int stack = StackTransfers();
        if (stack != 0) return stack;
        return Segments();
    }

    static int StackTransfers() {
        Span<byte> buffer = stackalloc byte[8];
        buffer[0] = 180;
        buffer[6] = 77;
        var source = new MemoryStream(new byte[] { 1, 2, 200, 128, 255 });
        source.ReadExactly(buffer.Slice(1, 5));
        if (buffer[0] != 180 || buffer[1] != 1 || buffer[5] != 255 || buffer[6] != 77) return 42;
        var sink = new MemoryStream();
        sink.Write(buffer.Slice(2, 3));
        byte[] result = sink.ToArray();
        return result.Length == 3 && result[0] == 2 && result[1] == 200 && result[2] == 128 ? 0 : 43;
    }

    static int SpanTransfers() {
        byte[] src = { 0x31, 0x80, 0xfe, 0, 0x73 };
        Stream input = new MemoryStream(src);
        byte[] dst = { 9, 9, 9, 9, 9, 9, 9 };
        var slice = new Span<byte>(dst, 1, 4);
        if (input.ReadAtLeast(slice, 0, true) != 0 || input.Position != 0) return 18;
        try { input.ReadAtLeast(slice, -1, false); return 19; }
        catch (ArgumentOutOfRangeException ex) { if (ex.ParamName != "minimumBytes") return 20; }
        try { input.ReadAtLeast(slice, 5, false); return 21; }
        catch (ArgumentOutOfRangeException ex) { if (ex.ParamName != "minimumBytes") return 22; }
        if (input.Position != 0 || dst[1] != 9) return 23;
        if (input.ReadAtLeast(slice, 2, true) != 4 || input.Position != 4) return 24;
        if (dst[0] != 9 || dst[1] != 49 || dst[2] != 128 || dst[3] != 254 || dst[4] != 0 || dst[5] != 9) return 25;
        if (input.ReadAtLeast(slice, 2, false) != 1 || dst[1] != 115 || dst[2] != 128) return 26;
        input.Position = 3;
        try { input.ReadExactly(slice); return 27; }
        catch (EndOfStreamException) {
            if (input.Position != 5 || dst[1] != 0 || dst[2] != 115 || dst[3] != 254) return 28;
        }
        input.Position = 1;
        input.ReadExactly(slice);
        if (dst[1] != 128 || dst[2] != 254 || dst[3] != 0 || dst[4] != 115 || dst[5] != 9) return 29;
        if (input.Read(slice) != 0) return 30;
        var sink = new MemoryStream();
        sink.Write(new ReadOnlySpan<byte>(dst, 2, 3));
        sink.Position = 0;
        if (sink.Read(slice) != 3 || dst[1] != 254 || dst[2] != 0 || dst[3] != 115 || dst[4] != 115) return 31;
        sink.Close();
        sink.ReadExactly(Span<byte>.Empty);
        try { sink.Read(slice); return 32; }
        catch (ObjectDisposedException) {}
        var shared = new byte[65540];
        shared[65536] = 42;
        shared[65537] = 250;
        var alias = new MemoryStream(shared);
        alias.ReadExactly(new Span<byte>(shared, 1, shared.Length - 1));
        if (shared[65537] != 42 || shared[65538] != 250) return 33;
        alias.Position = 2;
        alias.Write(new ReadOnlySpan<byte>(shared, 1, shared.Length - 2));
        if (shared[65538] != 42 || shared[65539] != 250) return 34;
        return 0;
    }

#endif
    static int Segments() {
        var bytes = new byte[] { 99, 7, 6, 5, 87 };
        var view = new MemoryStream(bytes, 1, 3, true, true);
        view.Position = 2;
        ArraySegment<byte> segment;
        if (!view.TryGetBuffer(out segment) || segment.Array != bytes ||
            segment.Offset != 1 || segment.Count != 3 || view.Position != 2) return 35;
        segment.Array[segment.Offset + 2] = 42;
        if (view.ReadByte() != 42) return 36;
        view.SetLength(2);
        view.Close();
        if (!view.TryGetBuffer(out segment) || segment.Array != bytes ||
            segment.Offset != 1 || segment.Count != 2) return 37;
        var hidden = new MemoryStream(bytes);
        if (hidden.TryGetBuffer(out segment) || segment.Array != null ||
            segment.Count != 0 || segment.Offset != 0) return 38;
        var grow = new MemoryStream(16);
        grow.WriteByte(7);
        if (!grow.TryGetBuffer(out segment) || segment.Array != grow.GetBuffer() ||
            segment.Count != 1 || segment.Offset != 0) return 39;
#if !MONO_PROFILE
        var readOnly = new MemoryStream(bytes, false);
        try { readOnly.Write(new ReadOnlySpan<byte>(bytes, 0, 1)); return 40; }
        catch (NotSupportedException) { if (readOnly.Position != 0) return 41; }
#endif
        return 0;
    }
}
