// SPDX-License-Identifier: MPL-2.0
using System;
using System.Net;
using System.Net.Sockets;

public static class NetMono {
    public static int Addresses() {
        IPAddress a;
        if (!IPAddress.TryParse("127.0.0.1", out a) || !a.Equals(IPAddress.Loopback) ||
            !IPAddress.IsLoopback(a) || a.AddressFamily != AddressFamily.InterNetwork) return 1;
        if (IPAddress.TryParse("256.1.2.3", out a) || a!=null) return 2;
        a = IPAddress.Parse("fe80::1234%5");
        if (a.ScopeId != 5 || !a.IsIPv6LinkLocal || a.GetAddressBytes()[15] != 0x34) return 3;
        if (!new IPAddress(a.GetAddressBytes(),5).Equals(a)) return 4;
        IPAddress v4 = new IPAddress(new byte[]{10,1,2,3});
        if (v4.ToString()!="10.1.2.3" || IPAddress.NetworkToHostOrder(IPAddress.HostToNetworkOrder(-321))!=-321) return 5;
        return 0;
    }
    public static int Endpoints() {
        EndPoint p=new IPEndPoint(IPAddress.Parse("192.0.2.42"),8080);
        SocketAddress buf=p.Serialize();
        if (buf.Size!=16 || buf.Family!=AddressFamily.InterNetwork || buf[2]!=31 || buf[3]!=144 || buf[7]!=42) return 6;
        if (!p.Equals(p.Create(buf))) return 7;
        buf[7]=43;
        if (p.Create(buf).ToString()!="192.0.2.43:8080" || p.ToString()!="192.0.2.42:8080") return 8;
        var host=new DnsEndPoint("example.invalid",80);
        if (host.Host!="example.invalid" || host.Port!=80 || host.AddressFamily!=AddressFamily.Unspecified) return 9;
        return 0;
    }
    // Only caller-owned stack storage, including an explicit embedded NUL.
    static unsafe int Strings() {
        char* p=stackalloc char[6];
        p[0]='x'; p[1]='字'; p[2]='\0'; p[3]='z'; p[4]='\ud800'; p[5]='\0';
        if (new string(p)!="x字" || new string(p,1,3)!="字\0z") return 12;
        string s=new string(p,3,2);
        if(s.Length!=2 || s[1]!='\ud800') return 13;
        p[3]='a';
        if (s[0]!='z') return 14;
        if (new string((char*)0).Length!=0 || new string((char*)0,0,0).Length!=0) return 15;
        try { new string(p,0,-1);return 16; } catch(ArgumentOutOfRangeException) {}
        return 0;
    }
    public static int Web() {
        if (WebUtility.HtmlEncode("<&>")!="&lt;&amp;&gt;" || WebUtility.HtmlDecode("&#x3042;")!="あ") return 10;
        if (WebUtility.UrlDecode("a+%2b%E3%81%82")!="a +あ" || WebUtility.UrlEncode("a +")!="a+%2B") return 11;
        return Strings();
    }
    public static int Main() {
        int r=Addresses();
        if (r==0) r=Endpoints();
        if (r==0) r=Web();
        return r;
    }
}
