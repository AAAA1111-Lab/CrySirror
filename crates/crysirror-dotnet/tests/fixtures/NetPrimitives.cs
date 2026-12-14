// SPDX-License-Identifier: MPL-2.0
using System;
using System.Net;
using System.Net.Sockets;
#pragma warning disable 0618
public static class NetPrimitives {
    public static int Addresses() {
        var local = IPAddress.Parse("127.1");
        if (!local.Equals(IPAddress.Loopback) || local.ToString() != "127.0.0.1" || !IPAddress.IsLoopback(local)) return 1;
        if (local.AddressFamily != AddressFamily.InterNetwork || local.Address != 0x0100007fL) return 2;
        local.Address = 0x04030201L;
        if (local.ToString() != "1.2.3.4" || !local.Equals(new IPAddress(0x04030201L))) return 3;
        if (!IPAddress.Parse("0300.0250.010.10").Equals(IPAddress.Parse("0xc0a8080a"))) return 4;
        if (IPAddress.Any.ToString() != "0.0.0.0" || IPAddress.Broadcast != IPAddress.None ||
            !IPAddress.IPv6None.Equals(IPAddress.IPv6Any) || !IPAddress.IsLoopback(IPAddress.IPv6Loopback)) return 5;
        var mapped = local.MapToIPv6();
        if (!mapped.IsIPv4MappedToIPv6 || !mapped.MapToIPv4().Equals(local) || mapped.ToString() != "::ffff:1.2.3.4") return 6;
        var ip = IPAddress.Parse("fe80::b%17");
        if (ip.ScopeId != 17 || !ip.IsIPv6LinkLocal || ip.IsIPv6SiteLocal) return 7;
        ip.ScopeId = 19;
        if (!new IPAddress(ip.GetAddressBytes(),19).Equals(ip) || ip.ToString() != "fe80::b%19") return 8;
        if (!IPAddress.Parse("ff01::1").IsIPv6Multicast || !IPAddress.Parse("fec0::").IsIPv6SiteLocal ||
            !IPAddress.Parse("2001::1").IsIPv6Teredo || !IPAddress.Parse("fd01::").IsIPv6UniqueLocal) return 9;
        if (IPAddress.NetworkToHostOrder(IPAddress.HostToNetworkOrder((short)-123)) != -123 ||
            IPAddress.NetworkToHostOrder(IPAddress.HostToNetworkOrder(128)) != 128 ||
            IPAddress.NetworkToHostOrder(IPAddress.HostToNetworkOrder(38654705664L)) != 38654705664L) return 10;
        if (!IPAddress.TryParse("::1",out var v6) || v6.GetHashCode()!=IPAddress.IPv6Loopback.GetHashCode()) return 11;
        if (!IPAddress.TryParse("::1".AsSpan(),out v6) || !IPAddress.Parse("::1".AsSpan()).Equals(v6)) return 12;
        return 0;
    }
    public static int Endpoints() {
        var ep = new IPEndPoint(0x0100007fL, 542);
        if (ep.Port != 542 || ep.ToString()!="127.0.0.1:542" || ep.AddressFamily!=AddressFamily.InterNetwork) return 13;
        ep.Address=IPAddress.IPv6Loopback;
        ep.Port=65535;
        if (ep.ToString()!="[::1]:65535" || !ep.Equals(IPEndPoint.Parse("[::1]:65535"))) return 14;
        if (!IPEndPoint.TryParse("[::1]:65535".AsSpan(),out var ipv6) || ipv6.GetHashCode()!=ep.GetHashCode()) return 15;
        if (!IPEndPoint.TryParse("127.1:80",out var ipv4) || !ipv4.Address.Equals(IPAddress.Loopback) || ipv4.Port!=80) return 16;
        var raw=IPEndPoint.Parse("[fe80::1%3]:3000".AsSpan());
        var sa=raw.Serialize();
        if (sa.Family!=AddressFamily.InterNetworkV6 || sa.Size!=28 || sa[2]!=11 || sa[3]!=184 || sa[8]!=254 || sa[24]!=3) return 17;
        if (!raw.Create(sa).Equals(raw)) return 18;
        EndPoint viaBase=new IPEndPoint(IPAddress.Loopback,500);
        if (!viaBase.Create(viaBase.Serialize()).Equals(viaBase)) return 19;
        var dns=new DnsEndPoint("NAME",120);
        if (dns.Host!="NAME" || dns.Port!=120 || dns.AddressFamily!=AddressFamily.Unspecified ||
            dns.ToString()!="Unspecified/NAME:120" || !dns.Equals(new DnsEndPoint("name",120,AddressFamily.Unspecified))) return 20;
        if (dns.GetHashCode()!=new DnsEndPoint("name",120).GetHashCode()) return 21;
        return 0;
    }
    public static int Buffers() {
        byte[] bytes={11,22,33,44};
        var ip=new IPAddress(bytes);
        bytes[0]=0;
        if(ip.GetAddressBytes()[0]!=11) return 22;
        Span<byte> outBytes=stackalloc byte[12];
        if (ip.TryWriteBytes(outBytes.Slice(1,3),out int n) || n!=0) return 23;
        if (!ip.TryWriteBytes(outBytes.Slice(1,4),out n) || n!=4 || outBytes[4]!=44) return 24;
        if (!new IPAddress(outBytes.Slice(1,4)).Equals(ip)) return 25;
        var v6=new IPAddress(new ReadOnlySpan<byte>(IPAddress.IPv6Loopback.GetAddressBytes()),5);
        if (v6.ScopeId!=5 || !ip.TryFormat(outBytes,out n) || n!=11 || outBytes[2]!=46) return 26;
        Span<char> chars=stackalloc char[16];
        if (!ip.TryFormat(chars,out n) || n!=11 || chars[10]!='4' || ip.TryFormat(chars.Slice(1,2),out n) || n!=0) return 27;
        var socket=new SocketAddress(AddressFamily.InterNetwork);
        var other=new SocketAddress(AddressFamily.InterNetwork,16);
        socket[3]=42;
        other.Buffer.Span[3]=42;
        if (socket.Size!=16 || SocketAddress.GetMaximumAddressSize(AddressFamily.InterNetworkV6)!=28 ||
            !socket.Equals(other) || !socket.Equals((object)other) || socket.GetHashCode()!=other.GetHashCode()) return 28;
        socket.Size=8;
        if(socket.Size!=8 || !socket.Equals(other) || socket.ToString()!="InterNetwork:8:{0,42,0,0,0,0}") return 29;
        return 0;
    }
    public static int Invalid() {
        if (IPAddress.TryParse("256.1.2.3",out var ip) || ip!=null || IPAddress.TryParse((string)null,out ip) || ip!=null) return 30;
        if (IPEndPoint.TryParse("::zz",out var ep) || ep!=null || IPEndPoint.TryParse("127.1:65536",out ep)) return 31;
        try { IPAddress.Parse("08.2.3.4"); return 32; } catch(FormatException) {}
        try { new IPAddress(new byte[3]); return 33; } catch(ArgumentException) {}
        try { new IPEndPoint(IPAddress.Any,-1); return 34; } catch(ArgumentOutOfRangeException ex) { if (ex.ParamName!="port") return 35; }
        try { new DnsEndPoint("bad",5,AddressFamily.Unix); return 36; } catch(ArgumentException) {}
        try { new IPAddress(-1L); return 37; } catch(ArgumentOutOfRangeException) {}
        return 0;
    }
    // Standard HTML 4 entity names and apos, checked against CoreCLR 8.
    static bool AllEntities() {
        const string names =
            "&AElig;&Aacute;&Acirc;&Agrave;&Alpha;&Aring;&Atilde;&Auml;&Beta;&Ccedil;" +
            "&Chi;&Dagger;&Delta;&ETH;&Eacute;&Ecirc;&Egrave;&Epsilon;&Eta;&Euml;" +
            "&Gamma;&Iacute;&Icirc;&Igrave;&Iota;&Iuml;&Kappa;&Lambda;&Mu;&Ntilde;" +
            "&Nu;&OElig;&Oacute;&Ocirc;&Ograve;&Omega;&Omicron;&Oslash;&Otilde;&Ouml;" +
            "&Phi;&Pi;&Prime;&Psi;&Rho;&Scaron;&Sigma;&THORN;&Tau;&Theta;" +
            "&Uacute;&Ucirc;&Ugrave;&Upsilon;&Uuml;&Xi;&Yacute;&Yuml;&Zeta;&aacute;" +
            "&acirc;&acute;&aelig;&agrave;&alefsym;&alpha;&amp;&and;&ang;&apos;" +
            "&aring;&asymp;&atilde;&auml;&bdquo;&beta;&brvbar;&bull;&cap;&ccedil;" +
            "&cedil;&cent;&chi;&circ;&clubs;&cong;&copy;&crarr;&cup;&curren;" +
            "&dArr;&dagger;&darr;&deg;&delta;&diams;&divide;&eacute;&ecirc;&egrave;" +
            "&empty;&emsp;&ensp;&epsilon;&equiv;&eta;&eth;&euml;&euro;&exist;" +
            "&fnof;&forall;&frac12;&frac14;&frac34;&frasl;&gamma;&ge;&gt;&hArr;" +
            "&harr;&hearts;&hellip;&iacute;&icirc;&iexcl;&igrave;&image;&infin;&int;" +
            "&iota;&iquest;&isin;&iuml;&kappa;&lArr;&lambda;&lang;&laquo;&larr;" +
            "&lceil;&ldquo;&le;&lfloor;&lowast;&loz;&lrm;&lsaquo;&lsquo;&lt;" +
            "&macr;&mdash;&micro;&middot;&minus;&mu;&nabla;&nbsp;&ndash;&ne;" +
            "&ni;&not;&notin;&nsub;&ntilde;&nu;&oacute;&ocirc;&oelig;&ograve;" +
            "&oline;&omega;&omicron;&oplus;&or;&ordf;&ordm;&oslash;&otilde;&otimes;" +
            "&ouml;&para;&part;&permil;&perp;&phi;&pi;&piv;&plusmn;&pound;" +
            "&prime;&prod;&prop;&psi;&quot;&rArr;&radic;&rang;&raquo;&rarr;" +
            "&rceil;&rdquo;&real;&reg;&rfloor;&rho;&rlm;&rsaquo;&rsquo;&sbquo;" +
            "&scaron;&sdot;&sect;&shy;&sigma;&sigmaf;&sim;&spades;&sub;&sube;" +
            "&sum;&sup;&sup1;&sup2;&sup3;&supe;&szlig;&tau;&there4;&theta;" +
            "&thetasym;&thinsp;&thorn;&tilde;&times;&trade;&uArr;&uacute;&uarr;&ucirc;" +
            "&ugrave;&uml;&upsih;&upsilon;&uuml;&weierp;&xi;&yacute;&yen;&yuml;" +
            "&zeta;&zwj;&zwnj;";
        const string expected =
            "\u00C6\u00C1\u00C2\u00C0\u0391\u00C5\u00C3\u00C4\u0392\u00C7" +
            "\u03A7\u2021\u0394\u00D0\u00C9\u00CA\u00C8\u0395\u0397\u00CB" +
            "\u0393\u00CD\u00CE\u00CC\u0399\u00CF\u039A\u039B\u039C\u00D1" +
            "\u039D\u0152\u00D3\u00D4\u00D2\u03A9\u039F\u00D8\u00D5\u00D6" +
            "\u03A6\u03A0\u2033\u03A8\u03A1\u0160\u03A3\u00DE\u03A4\u0398" +
            "\u00DA\u00DB\u00D9\u03A5\u00DC\u039E\u00DD\u0178\u0396\u00E1" +
            "\u00E2\u00B4\u00E6\u00E0\u2135\u03B1\u0026\u2227\u2220\u0027" +
            "\u00E5\u2248\u00E3\u00E4\u201E\u03B2\u00A6\u2022\u2229\u00E7" +
            "\u00B8\u00A2\u03C7\u02C6\u2663\u2245\u00A9\u21B5\u222A\u00A4" +
            "\u21D3\u2020\u2193\u00B0\u03B4\u2666\u00F7\u00E9\u00EA\u00E8" +
            "\u2205\u2003\u2002\u03B5\u2261\u03B7\u00F0\u00EB\u20AC\u2203" +
            "\u0192\u2200\u00BD\u00BC\u00BE\u2044\u03B3\u2265\u003E\u21D4" +
            "\u2194\u2665\u2026\u00ED\u00EE\u00A1\u00EC\u2111\u221E\u222B" +
            "\u03B9\u00BF\u2208\u00EF\u03BA\u21D0\u03BB\u2329\u00AB\u2190" +
            "\u2308\u201C\u2264\u230A\u2217\u25CA\u200E\u2039\u2018\u003C" +
            "\u00AF\u2014\u00B5\u00B7\u2212\u03BC\u2207\u00A0\u2013\u2260" +
            "\u220B\u00AC\u2209\u2284\u00F1\u03BD\u00F3\u00F4\u0153\u00F2" +
            "\u203E\u03C9\u03BF\u2295\u2228\u00AA\u00BA\u00F8\u00F5\u2297" +
            "\u00F6\u00B6\u2202\u2030\u22A5\u03C6\u03C0\u03D6\u00B1\u00A3" +
            "\u2032\u220F\u221D\u03C8\u0022\u21D2\u221A\u232A\u00BB\u2192" +
            "\u2309\u201D\u211C\u00AE\u230B\u03C1\u200F\u203A\u2019\u201A" +
            "\u0161\u22C5\u00A7\u00AD\u03C3\u03C2\u223C\u2660\u2282\u2286" +
            "\u2211\u2283\u00B9\u00B2\u00B3\u2287\u00DF\u03C4\u2234\u03B8" +
            "\u03D1\u2009\u00FE\u02DC\u00D7\u2122\u21D1\u00FA\u2191\u00FB" +
            "\u00F9\u00A8\u03D2\u03C5\u00FC\u2118\u03BE\u00FD\u00A5\u00FF" +
            "\u03B6\u200D\u200C";
        return WebUtility.HtmlDecode(names)==expected;
    }
    public static int Web() {
        if (!AllEntities()) return 49;
        byte[] all = new byte[256];
        for (int i=0;i<all.Length;i++) all[i]=(byte)i;
        var escaped = WebUtility.UrlEncodeToBytes(all,0,all.Length);
        var original = WebUtility.UrlDecodeToBytes(escaped,0,escaped.Length);
        if (original.Length!=256) return 50;
        for (int i=0;i<256;i++) if(original[i]!=i) return 51;
        if(WebUtility.HtmlDecode("&#xD800;&#1114112;&bad;")!="&#xD800;&#1114112;&bad;") return 52;

        string raw = "a <>\u00a0\u00ff\u0100❤🙆'\"&";
        string html = "a &lt;&gt;&#160;&#255;Ā❤&#128582;&#39;&quot;&amp;";
        if(WebUtility.HtmlEncode(raw)!=html || WebUtility.HtmlDecode(html)!=raw) return 40;
        if(WebUtility.HtmlDecode("&alpha;&AElig;&zwnj;&unknown;&#xD800;")!="αÆ\u200c&unknown;&#xD800;") return 41;
        if(WebUtility.UrlEncode("a *~?;漢")!="a+*%7E%3F%3B%E6%BC%A2" || WebUtility.UrlDecode("a%0X+%GG%2B%u00ff")!="a%0X %GG+%u00ff") return 42;
        byte[] input={3,0,255,43,32,0};
        byte[] encoded=WebUtility.UrlEncodeToBytes(input,1,4);
        if(encoded.Length!=10 || encoded[9]!=43 || encoded[1]!=48) return 43;
        byte[] output=WebUtility.UrlDecodeToBytes(encoded,0,encoded.Length);
        for(int i=0;i<4;i++) if(output[i]!=input[i+1]) return 44;
        if(WebUtility.UrlDecodeToBytes(null,-1,0)!=null || WebUtility.HtmlDecode(null)!=null) return 45;
        try{WebUtility.UrlEncodeToBytes(input,4,3);return 46;} catch(ArgumentOutOfRangeException e){if(e.ParamName!="count")return 47;}
        var writer=new System.IO.StringWriter();
        WebUtility.HtmlEncode(raw,writer);
        WebUtility.HtmlDecode(html,writer);
        if(writer.ToString()!=html+raw) return 48;
        return 0;
    }
    public static int Main() {
        int r=Addresses();
        if (r==0) r=Endpoints();
        if (r==0) r=Buffers();
        if (r==0) r=Invalid();
        return r==0 ? Web() : r;
    }
}
