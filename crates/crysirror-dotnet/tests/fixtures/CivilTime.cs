// SPDX-License-Identifier: MPL-2.0
using System;
using System.Globalization;

public static class CivilTime {
    static long Mix(long a,long b) => unchecked((a ^ b)*1099511628211L);
    static long Hash(string s) {
        long h=17;
        for(int i=0;i<s.Length;i++) h=Mix(h,s[i]);
        return h;
    }
    static T Read<T>(string value) where T:IParsable<T> => T.Parse(value,CultureInfo.InvariantCulture);
    static T ReadSpan<T>(ReadOnlySpan<char> value) where T:ISpanParsable<T> => T.Parse(value,CultureInfo.InvariantCulture);
    public static long Probe(int op,int i) {
        try {
            DateOnly d = i==0 ? default : i==1 ? DateOnly.MaxValue : i==2 ? new DateOnly(2024,2,29)
                : i==3 ? new DateOnly(2000,1,31) : i==4 ? new DateOnly(1900,3,1) : DateOnly.FromDayNumber(720000+i);
            TimeOnly t = i==0 ? default : i==1 ? TimeOnly.MaxValue : i==2 ? new TimeOnly(12,34,56,789,123)
                : i==3 ? new TimeOnly(23,59,59,999) : i==4 ? new TimeOnly(1,2,3) : new TimeOnly(i,45);
            int n=i-4;
            long ticks=i==0 ? long.MinValue : i==1 ? long.MaxValue : i==2 ? -1 : i==3 ? 1 : n*864000000000L+123;
            TimeSpan span=new TimeSpan(ticks);
            int a,b,c,f,g;
            var inv=CultureInfo.InvariantCulture;
            var styles=DateTimeStyles.AllowWhiteSpaces;
            switch(op) {
                case 0: return Mix(Mix(Mix(d.Year,d.Month),d.Day),Mix(d.DayNumber,Mix((int)d.DayOfWeek,d.DayOfYear)));
                case 1: return Mix(Mix(t.Hour,t.Minute),Mix(t.Second,Mix(t.Millisecond,Mix(t.Microsecond,t.Nanosecond))));
                case 2: return d.AddDays(n).DayNumber;
                case 3: return d.AddMonths(i==3 ? 1 : n).DayNumber;
                case 4: return d.AddYears(i==2 ? 1 : n).DayNumber;
                case 5: return Mix(t.Add(span,out a).Ticks,a);
                case 6: return Mix(t.AddHours(n*23.25,out a).Ticks,a);
                case 7: return Mix(t.AddMinutes(n*1000.5,out a).Ticks,a);
                case 8: return Mix(t.Add(span).Ticks,Mix(t.AddHours(n*1.25).Ticks,t.AddMinutes(n*.25).Ticks));
                case 9: return (new TimeOnly(0,1)-t).Ticks;
                case 10: return (t.IsBetween(new TimeOnly(21,0),new TimeOnly(1,0))?1:0)
                             +(t.IsBetween(t,t)?2:0)+(t.IsBetween(t,TimeOnly.MaxValue)?4:0)
                             +(t.IsBetween(TimeOnly.MinValue,t)?8:0);
                case 11: return DateOnly.FromDateTime(d.ToDateTime(t)).DayNumber;
                case 12: var dt=d.ToDateTime(t,(DateTimeKind)(i%3));return Mix(TimeOnly.FromDateTime(dt).Ticks,(int)dt.Kind);
                case 13: return TimeOnly.FromTimeSpan(t.ToTimeSpan()).Ticks;
                case 14: return Mix(d.GetHashCode(),t.GetHashCode());
                case 15: d.Deconstruct(out a,out b,out c);return Mix(Mix(a,b),c);
                case 16: t.Deconstruct(out a,out b);return Mix(a,b);
                case 17: t.Deconstruct(out a,out b,out c);return Mix(Mix(a,b),c);
                case 18: t.Deconstruct(out a,out b,out c,out f);return Mix(Mix(a,b),Mix(c,f));
                case 19: t.Deconstruct(out a,out b,out c,out f,out g);return Mix(Mix(a,b),Mix(c,Mix(f,g)));
                case 20: var e=new DateOnly(2024,2,29);return (d==e?1:0)+(d!=e?2:0)+(d<=e?4:0)+(d<e?8:0)+(d>=e?16:0)+(d>e?32:0)+64*d.CompareTo(e)+(d.Equals(e)?128:0);
                case 21: var u=new TimeOnly(1,2,3);return (t==u?1:0)+(t!=u?2:0)+(t<=u?4:0)+(t<u?8:0)+(t>=u?16:0)+(t>u?32:0)+64*t.CompareTo(u)+(t.Equals(u)?128:0);
                case 22: return Mix(d.CompareTo((object)d),t.CompareTo(null))+(d.Equals((object)d)?2:0)+(t.Equals((object)d)?4:0);
                case 23: return d.CompareTo((object)t);
                case 24: return TimeOnly.FromTimeSpan(span).Ticks;
                case 25: return new TimeOnly(ticks).Ticks;
                case 26: return DateOnly.FromDayNumber(i==0?int.MaxValue:n).DayNumber;
                case 27: return new DateOnly(2000+i,2,29).DayNumber;
                case 28: return new TimeOnly(23+i,59).Ticks;
                case 29: return new TimeOnly(0,0,0,1,999+i).Ticks;
                case 30: return d.ToDateTime(t,(DateTimeKind)i).Ticks;
                case 31: return d.AddDays(i%2==1 ? int.MinValue : int.MaxValue).DayNumber;
                case 32: return new DateOnly(2020+i,3,3,new GregorianCalendar()).DayNumber;
                case 33: return Hash(d.ToString("O",CultureInfo.InvariantCulture));
                case 34: return Hash(t.ToString("o"));
                case 35: return Mix(Hash(d.ToString("R")),Hash(t.ToString("R")));
                case 36: return Mix(Hash(d.ToString("yyyy'-'MMdd",CultureInfo.InvariantCulture)),Hash(t.ToString("HH\\:mm\\:ss.FFFFFFF",CultureInfo.InvariantCulture)));
                case 37: return Hash(t.ToString("yyyy"));
                case 38: return Hash(d.ToString("HH:mm"));
                case 39: return Mix(Hash(d.ToString(CultureInfo.InvariantCulture)),Hash(t.ToString(CultureInfo.InvariantCulture)));
                case 40: return Mix(Hash(d.ToLongDateString()),Hash(d.ToShortDateString()));
                case 41: return Mix(Hash(t.ToLongTimeString()),Hash(t.ToShortTimeString()));
                case 42: return Mix(Hash(t.ToString()),Hash(d.ToString()));
                case 43: return Mix(DateOnly.MinValue.DayNumber,TimeOnly.MinValue.Ticks);
                case 44: return new TimeOnly(0,59+i,0).Ticks;
                case 45: return new DateOnly(i,1,1).AddYears(9999).DayNumber;
                case 46: return d.AddMonths(int.MinValue).DayNumber;
                case 47: return Mix(((IComparable<DateOnly>)d).CompareTo(d),((IEquatable<TimeOnly>)t).Equals(t)?1:0);
                case 48: return new TimeOnly(0,0,0,0,0).AddMinutes(i==0?double.NaN:i==1?double.PositiveInfinity:i==2?double.NegativeInfinity:1.0000000001).Ticks;
                case >= 49 and < 75: {
                    DateOnly day;
                    string text = (new string[] {"2024-02-29", "1900-02-29", "2020-10-12 00:00", "2024-02-29Z", " 2024-02-29 ", "0001-01-01", "9999-12-31", "2000-02-29", "12/31/1999", ""})[i];
                    string fmt = "yyyy-MM-dd";
                    string[] formats = new string[]{"MM/dd/yyyy",fmt};
                    switch(op) {
                        case 49: return DateOnly.Parse(text).DayNumber;
                        case 50: return DateOnly.Parse(text,inv).DayNumber;
                        case 51: return DateOnly.Parse(text,inv,styles).DayNumber;
                        case 52: return DateOnly.ParseExact(text,fmt).DayNumber;
                        case 53: return DateOnly.ParseExact(text,fmt,inv,styles).DayNumber;
                        case 54: return DateOnly.ParseExact(text,formats).DayNumber;
                        case 55: return DateOnly.ParseExact(text,formats,inv,styles).DayNumber;
                        case 56: return DateOnly.Parse(text.AsSpan(),inv).DayNumber;
                        case 57: return DateOnly.Parse(text.AsSpan(),inv,styles).DayNumber;
                        case 58: return DateOnly.ParseExact(text.AsSpan(),fmt.AsSpan(),inv,styles).DayNumber;
                        case 59: return DateOnly.ParseExact(text.AsSpan(),formats).DayNumber;
                        case 60: return DateOnly.ParseExact(text.AsSpan(),formats,inv,styles).DayNumber;
                        case 61: return Mix(DateOnly.TryParse(text,out day)?1:0,day.DayNumber);
                        case 62: return Mix(DateOnly.TryParse(text,inv,out day)?1:0,day.DayNumber);
                        case 63: return Mix(DateOnly.TryParse(text,inv,styles,out day)?1:0,day.DayNumber);
                        case 64: return Mix(DateOnly.TryParseExact(text,fmt,out day)?1:0,day.DayNumber);
                        case 65: return Mix(DateOnly.TryParseExact(text,fmt,inv,styles,out day)?1:0,day.DayNumber);
                        case 66: return Mix(DateOnly.TryParseExact(text,formats,out day)?1:0,day.DayNumber);
                        case 67: return Mix(DateOnly.TryParseExact(text,formats,inv,styles,out day)?1:0,day.DayNumber);
                        case 68: return Mix(DateOnly.TryParse(text.AsSpan(),out day)?1:0,day.DayNumber);
                        case 69: return Mix(DateOnly.TryParse(text.AsSpan(),inv,out day)?1:0,day.DayNumber);
                        case 70: return Mix(DateOnly.TryParse(text.AsSpan(),inv,styles,out day)?1:0,day.DayNumber);
                        case 71: return Mix(DateOnly.TryParseExact(text.AsSpan(),fmt.AsSpan(),out day)?1:0,day.DayNumber);
                        case 72: return Mix(DateOnly.TryParseExact(text.AsSpan(),fmt.AsSpan(),inv,styles,out day)?1:0,day.DayNumber);
                        case 73: return Mix(DateOnly.TryParseExact(text.AsSpan(),formats,out day)?1:0,day.DayNumber);
                        case 74: return Mix(DateOnly.TryParseExact(text.AsSpan(),formats,inv,styles,out day)?1:0,day.DayNumber);
                        default: throw new InvalidOperationException();
                    }
                }
                case >= 75 and < 101: {
                    TimeOnly clock;
                    string text = (new string[] {"23:59:59", "24:01:00", "2024-01-01 00:00", "12:34:56Z", " 01:12:13 ", "00:00:00", "13:24:30", "11:04:13", "12:55", ""})[i];
                    string fmt = "HH:mm:ss";
                    string[] formats = new string[]{"HH:mm",fmt};
                    switch(op) {
                        case 75: return TimeOnly.Parse(text).Ticks;
                        case 76: return TimeOnly.Parse(text,inv).Ticks;
                        case 77: return TimeOnly.Parse(text,inv,styles).Ticks;
                        case 78: return TimeOnly.ParseExact(text,fmt).Ticks;
                        case 79: return TimeOnly.ParseExact(text,fmt,inv,styles).Ticks;
                        case 80: return TimeOnly.ParseExact(text,formats).Ticks;
                        case 81: return TimeOnly.ParseExact(text,formats,inv,styles).Ticks;
                        case 82: return TimeOnly.Parse(text.AsSpan(),inv).Ticks;
                        case 83: return TimeOnly.Parse(text.AsSpan(),inv,styles).Ticks;
                        case 84: return TimeOnly.ParseExact(text.AsSpan(),fmt.AsSpan(),inv,styles).Ticks;
                        case 85: return TimeOnly.ParseExact(text.AsSpan(),formats).Ticks;
                        case 86: return TimeOnly.ParseExact(text.AsSpan(),formats,inv,styles).Ticks;
                        case 87: return Mix(TimeOnly.TryParse(text,out clock)?1:0,clock.Ticks);
                        case 88: return Mix(TimeOnly.TryParse(text,inv,out clock)?1:0,clock.Ticks);
                        case 89: return Mix(TimeOnly.TryParse(text,inv,styles,out clock)?1:0,clock.Ticks);
                        case 90: return Mix(TimeOnly.TryParseExact(text,fmt,out clock)?1:0,clock.Ticks);
                        case 91: return Mix(TimeOnly.TryParseExact(text,fmt,inv,styles,out clock)?1:0,clock.Ticks);
                        case 92: return Mix(TimeOnly.TryParseExact(text,formats,out clock)?1:0,clock.Ticks);
                        case 93: return Mix(TimeOnly.TryParseExact(text,formats,inv,styles,out clock)?1:0,clock.Ticks);
                        case 94: return Mix(TimeOnly.TryParse(text.AsSpan(),out clock)?1:0,clock.Ticks);
                        case 95: return Mix(TimeOnly.TryParse(text.AsSpan(),inv,out clock)?1:0,clock.Ticks);
                        case 96: return Mix(TimeOnly.TryParse(text.AsSpan(),inv,styles,out clock)?1:0,clock.Ticks);
                        case 97: return Mix(TimeOnly.TryParseExact(text.AsSpan(),fmt.AsSpan(),out clock)?1:0,clock.Ticks);
                        case 98: return Mix(TimeOnly.TryParseExact(text.AsSpan(),fmt.AsSpan(),inv,styles,out clock)?1:0,clock.Ticks);
                        case 99: return Mix(TimeOnly.TryParseExact(text.AsSpan(),formats,out clock)?1:0,clock.Ticks);
                        case 100: return Mix(TimeOnly.TryParseExact(text.AsSpan(),formats,inv,styles,out clock)?1:0,clock.Ticks);
                        default: throw new InvalidOperationException();
                    }
                }
                case 101: {
                    var buffer=new char[32];
                    for(int j=0;j<buffer.Length;j++)buffer[j]=(char)41;
                    bool ok=t.TryFormat(buffer.AsSpan(1,i*3),out a,i%2==0?"O":"R",inv);
                    long hash=Mix(ok?1:0,a);
                    for(int j=0;j<buffer.Length;j++)hash=Mix(hash,buffer[j]);
                    return hash;
                }
                case 102: {
                    var buffer=new char[32];
                    for(int j=0;j<buffer.Length;j++)buffer[j]=(char)41;
                    bool ok=d.TryFormat(buffer.AsSpan(1,i*3),out a,i%2==0?"O":"R",inv);
                    long hash=Mix(ok?1:0,a);
                    for(int j=0;j<buffer.Length;j++)hash=Mix(hash,buffer[j]);
                    return hash;
                }
                case 103: {
                    var buffer=new byte[32];
                    for(int j=0;j<buffer.Length;j++)buffer[j]=(byte)41;
                    bool ok=t.TryFormat(buffer.AsSpan(1,i*3),out a,i%2==0?"O":"R",inv);
                    long hash=Mix(ok?1:0,a);
                    for(int j=0;j<buffer.Length;j++)hash=Mix(hash,buffer[j]);
                    return hash;
                }
                case 104: {
                    var buffer=new byte[32];
                    for(int j=0;j<buffer.Length;j++)buffer[j]=(byte)41;
                    bool ok=d.TryFormat(buffer.AsSpan(1,i*3),out a,i%2==0?"O":"R",inv);
                    long hash=Mix(ok?1:0,a);
                    for(int j=0;j<buffer.Length;j++)hash=Mix(hash,buffer[j]);
                    return hash;
                }
                case 105: return DateOnly.ParseExact("Thu, 29 Feb 2024","R").DayNumber;
                case 106: return TimeOnly.ParseExact("01:02:03.4567890","O").Ticks;
                case 107: return DateOnly.TryParse((string)null,out var result)?1:0;
                case 108: return TimeOnly.Parse((string)null).Ticks;
                case 109: return DateOnly.Parse("2024-01-01", inv, DateTimeStyles.AssumeLocal).DayNumber;
                case 110: return TimeOnly.TryParse("12:12", inv, DateTimeStyles.AdjustToUniversal,out var h)?1:0;
                case 111: return t.Equals((object)t)?1:0;
                case 112: return d.Equals((object)t)?1:0;
                case 113: return DateTime.ParseExact("2024-02-29","yyyy-MM-dd",inv).Ticks;
                case 114: return DateTimeOffset.Parse("2000-01-01T01:02:03+00:00",inv).Ticks;
                case 115: return Read<DateOnly>("2024-02-29").DayNumber;
                case 116: return ReadSpan<TimeOnly>("10:20:45".AsSpan()).Ticks;
                case 117: return Hash(((IFormattable)t).ToString("T",inv));
                case 118: return Hash(((IFormattable)d).ToString("D",inv));
                case 119: return Hash(d.ToString("yyyy-MM-dd 'at' dddd",inv));
                case 120: return Hash(t.ToString("HH:mm:ss.fffffff 'y'",inv));
                case 121: return Hash(d.ToString("yyyy/MM/dd:dd",inv));
                case 122: return Hash(t.ToString("HH/mm/ss",inv));
                case 123: return DateOnly.TryParseExact("2020-01-01 23:59","yyyy-MM-dd HH:mm",inv,styles,out var badDate)?badDate.DayNumber:-99;
                case 124: return TimeOnly.TryParseExact("2024-01-01 13:45","yyyy-MM-dd HH:mm",inv,styles,out var badTime)?badTime.Ticks:-99;
                case 125: return TimeOnly.ParseExact("23:59:55","R",inv,styles).Ticks;
                case 126: return DateOnly.ParseExact("2024-02-29","O",inv,styles).DayNumber;
                case 127: return DateOnly.ParseExact("2024-02-29","?",inv,styles).DayNumber;
                case 128: return ((object)t).GetHashCode();
                case 129: return ((object)d).GetHashCode();
                case 130: return Mix(Hash(((object)t).ToString()),Hash(((object)d).ToString()));
                case 131: return ((object)d).Equals((object)t)?1:0;
                case 132: return ((object)t).Equals((object)t)?1:0;
                case 133: return Mix(((IComparable)d).CompareTo((object)d),((IComparable)t).CompareTo((object)t));
                case 134: return new DateTime(2000,2,29).AddYears(n).AddMonths(n).Ticks;
                default: throw new InvalidOperationException();
            }
        }
        catch(ArgumentNullException){return -801;}
        catch(ArgumentOutOfRangeException){return -802;}
        catch(ArgumentException){return -803;}
        catch(FormatException){return -804;}
        catch(OverflowException){return -805;}
    }
    public static void Main() {
        for(int op=0;op<135;op++) for(int i=0;i<10;i++)
            Console.WriteLine("{0} {1} {2}",op,i,Probe(op,i));
    }
}
