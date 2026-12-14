# SPDX-License-Identifier: MPL-2.0
"""Emit a net8 C# harness with concrete calls (no reflection in the VM)."""
print("""#nullable disable
using System;
using System.Globalization;
public static class PrimitiveParse {
    public static int Matrix() {
        var c = CultureInfo.InvariantCulture;
        const NumberStyles style = NumberStyles.Integer;
        ReadOnlySpan<char> chars = "42".AsSpan();
        ReadOnlySpan<byte> bytes = new byte[] {52, 50};
        ReadOnlySpan<char> badChars = "4x".AsSpan();
        ReadOnlySpan<byte> badBytes = new byte[] {52, 120};
""")
types = "sbyte byte short ushort int uint long ulong nint nuint float double".split()
count = 0
for t in types:
    print("        {")
    print(f"            {t} n;")
    for source, bad in [('"42"', '"4x"'), ("chars", "badChars"), ("bytes", "badBytes")]:
        for method in ["Parse", "TryParse"]:
            for options in ["", ", c", ", style", ", style, c"]:
                if options == ", style" and (method == "TryParse" or source != '"42"'):
                    continue
                if not options and method == "Parse" and source != '"42"':
                    continue
                count += 1
                if method == "Parse":
                    expr = f"{t}.Parse({source}{options}) != 42"
                else:
                    expr = f"!{t}.TryParse({source}{options}, out n) || n != 42"
                print(f"            if ({expr}) return {count};")
                if method == "Parse":
                    print(f"            try {{ {t}.Parse({bad}{options}); return {count + 204}; }}")
                    print("            catch (FormatException) {}")
                else:
                    print(f"            if ({t}.TryParse({bad}{options}, out n) || n != 0) return {count + 204};")
    print("        }")
assert count == 204
print("""
        return 0;
    }

    public static int Edges() {
        var c = CultureInfo.InvariantCulture;
        if (sbyte.Parse("ff",NumberStyles.HexNumber,c)!=-1 ||
            short.Parse("8000",NumberStyles.HexNumber,c)!=short.MinValue ||
            int.Parse("FFFFFFFF",NumberStyles.HexNumber,c)!=-1 ||
            ulong.Parse("18446744073709551615",NumberStyles.Integer,c)!=ulong.MaxValue ||
            long.Parse("-9223372036854775808",NumberStyles.Integer,c)!=long.MinValue) return 1;
        if (byte.Parse("11111111", NumberStyles.BinaryNumber,c)!=255) return 2;
        if (uint.TryParse("-1",NumberStyles.Integer,c,out uint u) || u!=0) return 3;
        if (uint.TryParse("4294967296",NumberStyles.Integer,c,out u) || u!=0) return 4;
        if (uint.Parse("123.000",NumberStyles.Number,c)!=123) return 5;
        if (int.Parse("(1,200)",NumberStyles.Any,c)!=-1200 ||
            int.Parse("1.2e3",NumberStyles.Float,c)!=1200) return 6;
        if (ushort.TryParse("123.4",NumberStyles.Number,c,out ushort us) || us!=0) return 7;
        if (short.TryParse((string)null,NumberStyles.Integer,c,out short s) || s!=0) return 8;
        if (int.TryParse(new byte[]{0xff,49},NumberStyles.Integer,c,out int n) || n!=0) return 9;
        try { byte.Parse("100",NumberStyles.HexNumber,c); return 10; }
        catch(OverflowException) {}
        try { int.Parse("z",NumberStyles.Integer,c); return 11; }
        catch(FormatException) {}
        try { int.TryParse("12",NumberStyles.AllowHexSpecifier|NumberStyles.AllowLeadingSign,c,out n); return 12; }
        catch(ArgumentException e) { if(e.ParamName!="style") return 13; }
        try { double.Parse((string)null,NumberStyles.Float,c);return 14; }
        catch(ArgumentNullException e) { if(e.ParamName!="s")return 15; }
        var fmt=new NumberFormatInfo();
        fmt.NumberDecimalSeparator=",";
        fmt.NumberGroupSeparator=".";
        fmt.NegativeSign="minus";
        if(double.Parse("minus1.234,5",NumberStyles.Number,fmt)!=-1234.5) return 16;
        if(!float.TryParse("-0.00",NumberStyles.Float,c,out float f) || BitConverter.SingleToInt32Bits(f)!=int.MinValue) return 17;
        if(float.Parse("1.0000000596046447753906251",NumberStyles.Float,c)!=1.00000011920928955078125f) return 18;
        if(!double.IsNaN(double.Parse("NaN",c))) return 19;
        if(int.TryParse(" 1",NumberStyles.None,c,out n))return 20;
        return 0;
    }
    public static int Main() {
        int r=Matrix();
        return r!=0 ? 1 : Edges();
    }
}
""")
