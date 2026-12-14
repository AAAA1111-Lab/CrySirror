// SPDX-License-Identifier: MPL-2.0
using System;
using System.Buffers;
using System.Buffers.Text;

public static class Utf8Extended {
    // Include all bytes (also the two guard regions), return value, exception
    // and byref outputs, including the original value on an exceptional exit.
    static long Mix(long h,long v) => unchecked((h ^ v)*1099511628211L);
    static long Bits(decimal d) {
        var b=decimal.GetBits(d);
        return Mix(Mix(Mix(b[0],b[1]),b[2]),b[3]);
    }
    const string Formats="\0GgFfEeRrNnPpCcXlOctT";
    public static long Format(int k,int i) {
        char c=Formats[i%Formats.Length];
        int mode=i/Formats.Length;
        var format=c=='\0'? default : new StandardFormat(c,(byte)(mode==1?2:255));
        var buf=new byte[80]; for(int j=0;j<buf.Length;j++)buf[j]=0x5a;
        var dst=new Span<byte>(buf,2,mode==2?2:76);
        int n=-77;
        bool ok=false;
        int err=0;
        try {
            var date=new DateTime(2020,3,12,14,20,2,DateTimeKind.Utc);
            switch(k) {
                case 0: ok=Utf8Formatter.TryFormat(mode==3?-0.0f:1234.625f,dst,out n,format); break;
                case 1: ok=Utf8Formatter.TryFormat(mode==3?double.NegativeInfinity:-1234.375,dst,out n,format); break;
                case 2: ok=Utf8Formatter.TryFormat(mode==3?decimal.MaxValue:-1234.3750m,dst,out n,format); break;
                case 3: ok=Utf8Formatter.TryFormat(new TimeSpan(mode==3?long.MinValue:-901231230000L),dst,out n,format); break;
                case 4: ok=Utf8Formatter.TryFormat(mode==3?new DateTime(1):date,dst,out n,format); break;
                case 5: ok=Utf8Formatter.TryFormat(new DateTimeOffset(2020,3,12,14,20,2,TimeSpan.FromHours(mode==3?5.5:-4)),dst,out n,format); break;
            }
        } catch(FormatException){err=1;} catch(NotSupportedException){err=2;}
        long h=Mix(err*2+(ok?1:0),n);
        for(int j=0;j<buf.Length;j++)h=Mix(h,buf[j]);
        return h;
    }
    static string Sample(int k,int id) {
        if(k<3) {
            switch(id) {
                case 0:return "12.4!";
                case 1:return " +2.5";
                case 2:return "-.4e2x";
                case 3:return "nan";
                case 4:return "1e!";
                case 5:return "1.2e+03";
                case 6:return "Infinity";
                case 7:return "0.";
                case 8:return "+NaN";
                case 9:return "-INFINITY";
                case 10:return "1,234";
                case 11:return "-0.0000";
                case 12:return "79228162514264337593543950336";
                case 13:return "1e380";
                case 14:return "1e-400";
                case 15:return "+.3";
            }
        }
        if(k==3) {
            switch(id) {
                case 0:return "12";
                case 1:return " 1";
                case 2:return "1:2:3.45!";
                case 3:return "01:02";
                case 4:return "1.2";
                case 5:return "1.2:3";
                case 6:return "1.2:3:4";
                case 7:return "1:2:3:4";
                case 8:return "1:02:03:04.56";
                case 9:return "1:02:03:04.56789012";
                case 10:return "24:00";
                case 11:return "24:00:00";
                case 12:return "1:2:3.";
                case 13:return "12-1";
                case 14:return "-10675199.02:48:05.4775808";
                case 15:return "10675199.02:48:05.4775808";
            }
        }
        switch(id) {
            case 0:return "03/12/2020 14:20:02 -04:00";
            case 1:return "03/12/2020 14:20:02";
            case 2:return "Thu, 12 Mar 2020 18:20:02 GMT";
            case 3:return "thu, 12 mar 2020 18:20:02 gmt";
            case 4:return "2020-03-12T14:20:02.0000000-04:00";
            case 5:return "2020-03-12T14:20:02.0000000Z";
            case 6:return "2020-03-12T14:20:02.0000000z";
            case 7:return "2020-03-12T14:20:02.0000000x";
            case 8:return "2020-03-12T14:20:02.0000000+02";
            case 9:return "2020-02-29T23:59:59.9876543+14:00";
            case 10:return "2020-02-29T23:59:59.9876543+14:01";
            case 11:return "2019-02-29T23:59:59.9876543";
            case 12:return "Wed, 12 Mar 2020 18:20:02 GMT";
            case 13:return "01/01/0001 00:00:00 +01:00";
            case 14:return "2020-03-12T24:20:02.0000000";
        }
        return "";
    }
    public static long Parse(int k,int i) {
        if(i==-1) {
            var bytes=new byte[]{49};
            int count=42;
            float single=42;
            double dbl=42;
            decimal dec=42;
            var span=new TimeSpan(42);
            var date=new DateTime(42);
            var offset=new DateTimeOffset(42,TimeSpan.Zero);
            try {
                switch(k){
                    case 0:Utf8Parser.TryParse(bytes,out single,out count,'X');break;
                    case 1:Utf8Parser.TryParse(bytes,out dbl,out count,'X');break;
                    case 2:Utf8Parser.TryParse(bytes,out dec,out count,'X');break;
                    case 3:Utf8Parser.TryParse(bytes,out span,out count,'X');break;
                    case 4:Utf8Parser.TryParse(bytes,out date,out count,'X');break;
                    case 5:Utf8Parser.TryParse(bytes,out offset,out count,'X');break;
                }
            } catch(FormatException) {
                switch(k){
                    case 0:return Mix(count,BitConverter.SingleToInt32Bits(single));
                    case 1:return Mix(count,BitConverter.DoubleToInt64Bits(dbl));
                    case 2:return Mix(count,Bits(dec));
                    case 3:return Mix(count,span.Ticks);
                    case 4:return Mix(count,date.Ticks);
                    case 5:return Mix(count,offset.Ticks);
                }
            }
            return -1;
        }
        string symbols=k<3?"\0GgFfEeX":k==3?"\0GgcTtX":"\0GROlX";
        char c=symbols[i%symbols.Length];
        string str=Sample(k,i/symbols.Length);
        var buf=new byte[str.Length+2];
        for(int j=0;j<str.Length;j++)buf[j+1]=(byte)str[j];
        buf[buf.Length-1]=255;
        var src=new ReadOnlySpan<byte>(buf,1,str.Length+1);
        int n=-77;
        long bits=-888;
        bool ok=false;
        int err=0;
        try {
            switch(k) {
                case 0:ok=Utf8Parser.TryParse(src,out float f,out n,c);bits=BitConverter.SingleToInt32Bits(f);break;
                case 1:ok=Utf8Parser.TryParse(src,out double d,out n,c);bits=BitConverter.DoubleToInt64Bits(d);break;
                case 2:ok=Utf8Parser.TryParse(src,out decimal m,out n,c);bits=Bits(m);break;
                case 3:ok=Utf8Parser.TryParse(src,out TimeSpan t,out n,c);bits=t.Ticks;break;
                case 4:ok=Utf8Parser.TryParse(src,out DateTime dt,out n,c);bits=Mix(dt.Ticks,(int)dt.Kind);break;
                case 5:ok=Utf8Parser.TryParse(src,out DateTimeOffset dto,out n,c);bits=Mix(dto.Ticks,dto.Offset.Ticks);break;
            }
        } catch(FormatException){err=1;}
        return Mix(Mix(err*2+(ok?1:0),n),bits);
    }
    public static void Main(){
        for(int k=0;k<6;k++){
            for(int i=0;i<Formats.Length*4;i++) Console.WriteLine($"Format {k} {i} {Format(k,i)}");
            for(int i=-1;i<16*(k<3?8:k==3?7:6);i++) Console.WriteLine($"Parse {k} {i} {Parse(k,i)}");
        }
    }
}
