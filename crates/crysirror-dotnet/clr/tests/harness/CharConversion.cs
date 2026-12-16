using System;

static class CharConversion {
    public static int Main() {
        if (Convert.ToChar(65) != 'A' || Convert.ToChar(0) != 0 ||
            Convert.ToChar(65535u) != 65535 || Convert.ToChar((long)0xd800) != 0xd800 ||
            Convert.ToInt32((char)0xffff) != 65535 ||
            Convert.ToChar(" ") != ' ' || Convert.ToChar("海", null) != '海') return 1;
        try { Convert.ToChar(-1); return 2; } catch (OverflowException) {}
        try { Convert.ToChar(65536); return 3; } catch (OverflowException) {}
        try { Convert.ToChar(ulong.MaxValue); return 4; } catch (OverflowException) {}
        try { Convert.ToChar("ab"); return 5; } catch (FormatException) {}
        try { Convert.ToChar((string)null); return 6; } catch (ArgumentNullException) {}
        try { Convert.ToChar(true); return 7; } catch (InvalidCastException) {}
        if (Convert.ToInt32("0xD800", 16) != 0xd800 || Convert.ToInt32("FFFFFFFF", 16) != -1 ||
            Convert.ToInt32("-2147483648", 10) != int.MinValue ||
            Convert.ToInt32("101", 2) != 5 || Convert.ToInt32("+77", 8) != 63 ||
            Convert.ToInt32(null, 16) != 0) return 8;
        try { Convert.ToInt32(" 1", 16); return 9; } catch (FormatException) {}
        try { Convert.ToInt32("fffffffff", 16); return 10; } catch (OverflowException) {}
        try { Convert.ToInt32("-a", 16); return 11; } catch (ArgumentException) {}
        try { Convert.ToInt32("1", 3); return 12; } catch (ArgumentException) {}
        if (Convert.ToChar((object)null) != 0 || Convert.ToChar((object)'A') != 'A') return 13;
        return 0;
    }
}
