//! Gregorian-based offset and era calendars for the pinned CoreCLR 8 profile.
//! This is arithmetic and managed dispatch; no host locale or external crate is
//! consulted. The five Japanese eras are explicit profile data, not a claim to
//! track future OS era database updates.
use super::*;

const THAI: &str = "System.Globalization.ThaiBuddhistCalendar";
const KOREAN: &str = "System.Globalization.KoreanCalendar";
const TAIWAN: &str = "System.Globalization.TaiwanCalendar";
const JAPANESE: &str = "System.Globalization.JapaneseCalendar";
const STRICT_ERAS: u32 = 0xfcbd_b100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind { Thai, Korean, Taiwan, Japanese }
#[derive(Clone, Copy)]
struct Era { id: i32, start: i64, offset: i32, low: i32, high: i32 }
const THAI_ERAS: &[Era] = &[Era { id:1, start:0, offset:-543, low:544, high:10542 }];
const KOREAN_ERAS: &[Era] = &[Era { id:1, start:0, offset:-2333, low:2334, high:12332 }];
const TAIWAN_ERAS: &[Era] = &[Era { id:1, start:603_052_128_000_000_000, offset:1911, low:1, high:8088 }];
const JAPANESE_ERAS: &[Era] = &[
    Era { id:5, start:636_922_656_000_000_000, offset:2018, low:1, high:7981 },
    Era { id:4, start:627_358_176_000_000_000, offset:1988, low:1, high:31 },
    Era { id:3, start:607_779_936_000_000_000, offset:1925, low:1, high:64 },
    Era { id:2, start:603_234_432_000_000_000, offset:1911, low:1, high:15 },
    Era { id:1, start:589_384_512_000_000_000, offset:1867, low:1, high:45 },
];
pub(super) fn is_name(name: &str) -> bool { matches!(name,THAI|KOREAN|TAIWAN|JAPANESE) }
impl Kind {
    pub(super) fn receiver(vm: &mut Runtime, receiver: &Value) -> Result<Option<Self>> {
        let actual = vm.value_type(&vm.deref(receiver)?)?;
        if actual.is_builtin() {
            return Ok(match vm.base_type_name(&actual)?.as_str() {
                THAI => Some(Self::Thai), KOREAN => Some(Self::Korean),
                TAIWAN => Some(Self::Taiwan), JAPANESE => Some(Self::Japanese),
                _ => None,
            });
        }
        for (name, kind) in [(THAI,Self::Thai),(KOREAN,Self::Korean),(TAIWAN,Self::Taiwan),(JAPANESE,Self::Japanese)] {
            let ty=vm.builtin_type(name);
            if vm.type_assignable(&actual,&ty)? { return Ok(Some(kind)); }
        }
        Ok(None)
    }
    fn eras(self) -> &'static [Era] { match self {Self::Thai=>THAI_ERAS,Self::Korean=>KOREAN_ERAS,Self::Taiwan=>TAIWAN_ERAS,Self::Japanese=>JAPANESE_ERAS} }
    fn minimum(self) -> i64 { self.eras().last().unwrap().start }
    fn default_two_digit(self) -> i32 { match self {Self::Thai=>2572,Self::Korean=>4362,Self::Taiwan|Self::Japanese=>99} }
    fn era_at(self, vm:&mut Runtime, t:i64) -> VmResult<Era> {
        self.eras().iter().find(|e|t>=e.start).copied().ok_or_else(||parameter(vm,"time"))
    }
    fn gregorian_year(self,vm:&mut Runtime,year:i32,era:i32)->VmResult<i32> {
        // Negative years precede era validation in the selected reference.
        if year<0 {return Err(parameter(vm,"year"));}
        let era=if era==0 {self.eras()[0].id}else{era};
        let Some((index,record))=self.eras().iter().enumerate().find(|(_,e)|e.id==era) else {return Err(parameter(vm,"era"));};
        if year<record.low {return Err(parameter(vm,"year"));}
        if year>record.high {
            if self!=Self::Japanese || strict_eras(vm)? {return Err(parameter(vm,"year"));}
            // CoreCLR's compatibility mode counts the full year range of each
            // following era. Shared transition years are intentionally counted
            // twice. Arithmetic queries may consequently reach Gregorian year
            // 10000+, while constructing a DateTime still rejects that date.
            let remaining=year-record.high;
            let subsequent:i32=self.eras()[..index].iter().map(|e|e.high).sum();
            if remaining>subsequent {return Err(parameter(vm,"year"));}
        }
        Ok(year+record.offset)
    }
}

fn strict_eras(vm:&mut Runtime)->Result<bool> {
    let owner=vm.builtin_type(JAPANESE);let key=field(&owner,STRICT_ERAS);
    if let Some(value)=vm.statics.get(&key) {return Ok(value.as_i32()?!=0);}
    let name:Vec<u16>="Switch.System.Globalization.EnforceJapaneseEraYearRanges".encode_utf16().collect();
    let enabled=crate::runtime::app_context::get_switch(vm,&name)?.unwrap_or(false);
    vm.statics.insert(key,Value::I32(i32::from(enabled)));Ok(enabled)
}

fn input_ticks(vm:&mut Runtime,receiver:&Value,time:&Value)->VmResult<i64> {
    let value=ticks(vm,time)?;
    let lo=virtual_call(vm,receiver,"get_MinSupportedDateTime",&[],"System.DateTime",&[])?;
    let below=value<ticks(vm,&lo)?;
    let above=if below {false}else {let hi=virtual_call(vm,receiver,"get_MaxSupportedDateTime",&[],"System.DateTime",&[])?;value>ticks(vm,&hi)?};
    if below||above {
        // The exception message observes the two virtual range properties too.
        virtual_call(vm,receiver,"get_MinSupportedDateTime",&[],"System.DateTime",&[])?;
        virtual_call(vm,receiver,"get_MaxSupportedDateTime",&[],"System.DateTime",&[])?;
        return Err(parameter(vm,"time"));
    }
    Ok(value)
}
fn raw_days(year:i32,month:i32)->i32 {match month {2=>if leap(year){29}else{28},4|6|9|11=>30,_=>31}}
fn date_error()->Trap {managed("System.ArgumentOutOfRangeException","Year, month, and day describe an unrepresentable DateTime.").into()}
fn solar_add_months(vm:&mut Runtime,receiver:&Value,time:&Value,amount:i32)->VmResult<Value> {
    if !(-120_000..=120_000).contains(&amount) {return Err(parameter(vm,"months"));}
    input_ticks(vm,receiver,time)?;
    add_months(vm,receiver,time,amount)
}
fn week_number(value:i64,rule:i32,first:i32)->Result<i32> {
    let (year,_,_)=date_parts(value)?;
    let day=(value/DAY-days_before_year(year)) as i32;
    let january=((days_before_year(year)+1)%7) as i32;
    let compute=|day:i32,january:i32|->Option<i32>{
        if rule==0 {return Some((day+(january-first+14)%7)/7+1);}
        let full=if rule==1 {7}else{4};let mut offset=(first-january+14)%7;
        if offset!=0&&offset>=full {offset-=7;}
        let index=day-offset;if index<0 {None}else{Some(index/7+1)}
    };
    if let Some(number)=compute(day,january){return Ok(number);}
    let previous_days=if year>1&&leap(year-1){366}else{365};
    let previous_january=(january-previous_days%7+7)%7;
    Ok(compute(previous_days-1,previous_january).unwrap_or(1))
}

pub(super) fn execute(vm:&mut Runtime,kind:Kind,method:&ExternalMethod,args:&[Value],parameters:&[String])->VmResult<Option<Value>> {
    let receiver=&args[0];let a=&args[1..];let name=method.name.as_str();
    let value=match name {
        ".ctor"=>{put(vm,receiver,TWO_DIGIT_YEAR,kind.default_two_digit())?;put(vm,receiver,READ_ONLY,0)?;return Ok(None);}
        "get_MinSupportedDateTime"=>vm.time_value("System.DateTime",kind.minimum(),0,0),
        "get_MaxSupportedDateTime"=>vm.time_value("System.DateTime",MAX_DATE,0,0),
        "get_AlgorithmType"=>Value::I32(1),
        "get_DaysInYearBeforeMinSupportedYear"=>Value::I32(365),
        "get_TwoDigitYearMax"=>Value::I32(get(vm,receiver,TWO_DIGIT_YEAR,kind.default_two_digit())?),
        "set_TwoDigitYearMax"=>{writable(vm,receiver)?;let n=a[0].as_i32()?;if !(99..=kind.eras()[0].high).contains(&n){return Err(parameter(vm,"value"));}put(vm,receiver,TWO_DIGIT_YEAR,n)?;return Ok(None);}
        "ToFourDigitYear"=>{
            let n=a[0].as_i32()?;
            if n<0 {return Err(parameter(vm,"year"));}
            if matches!(kind,Kind::Taiwan|Kind::Japanese){if n<1||n>kind.eras()[0].high{return Err(parameter(vm,"year"));}Value::I32(n)}else{
                let upper=virtual_call(vm,receiver,"get_TwoDigitYearMax",&[],"System.Int32",&[])?.as_i32()?;
                if n<100 {Value::I32((upper/100).wrapping_sub(i32::from(n>upper%100)).wrapping_mul(100).wrapping_add(n))}else{if n<kind.eras()[0].low||n>kind.eras()[0].high{return Err(parameter(vm,"year"));}Value::I32(n)}
            }
        }
        "get_Eras"=>Value::Object(vm.make_array(TypeHandle::builtin(8),kind.eras().iter().map(|e|Value::I32(e.id)).collect())?),
        "GetEra"=>{let t=ticks(vm,&a[0])?;Value::I32(kind.era_at(vm,t)?.id)}
        "GetYear"|"GetMonth"|"GetDayOfMonth"|"GetDayOfYear"|"GetDayOfWeek"=>{
            let t=input_ticks(vm,receiver,&a[0])?;let(y,m,d)=date_parts(t)?;
            Value::I32(match name{"GetYear"=>y-kind.era_at(vm,t)?.offset,"GetMonth"=>m,"GetDayOfMonth"=>d,"GetDayOfYear"=>(t/DAY-days_before_year(y)+1)as i32,_=>((t/DAY+1)%7)as i32})
        }
        "GetHour"|"GetMinute"|"GetSecond"|"GetMilliseconds"=>{let t=ticks(vm,&a[0])?;match name{"GetHour"=>Value::I32((t/HOUR%24)as i32),"GetMinute"=>Value::I32((t/MINUTE%60)as i32),"GetSecond"=>Value::I32((t/SECOND%60)as i32),_=>Value::F64((t/10000%1000)as f64)}}
        "GetDaysInMonth"|"IsLeapMonth"=>{let y=kind.gregorian_year(vm,a[0].as_i32()?,a[2].as_i32()?)?;let m=a[1].as_i32()?;month(vm,m)?;Value::I32(if name=="IsLeapMonth"{0}else{raw_days(y,m)})}
        "GetDaysInYear"|"GetMonthsInYear"|"IsLeapYear"|"GetLeapMonth"=>{let y=kind.gregorian_year(vm,a[0].as_i32()?,a[1].as_i32()?)?;Value::I32(match name{"GetDaysInYear"=>if leap(y){366}else{365},"GetMonthsInYear"=>12,"GetLeapMonth"=>0,_=>i32::from(leap(y))})}
        "IsLeapDay"=>{let y=kind.gregorian_year(vm,a[0].as_i32()?,a[3].as_i32()?)?;let m=a[1].as_i32()?;month(vm,m)?;let d=a[2].as_i32()?;if d<1||d>raw_days(y,m){return Err(parameter(vm,"day"));}Value::I32(i32::from(m==2&&d==29&&leap(y)))}
        "ToDateTime"=>{
            let y=kind.gregorian_year(vm,a[0].as_i32()?,a[7].as_i32()?)?;
            let day=date_ticks(y,a[1].as_i32()?,a[2].as_i32()?).map_err(|_|date_error())?;
            let(h,m,s,ms)=(a[3].as_i32()?,a[4].as_i32()?,a[5].as_i32()?,a[6].as_i32()?);
            if !(0..24).contains(&h)||!(0..60).contains(&m)||!(0..60).contains(&s){return Err(date_error());}
            if !(0..=999).contains(&ms){return Err(parameter(vm,"millisecond"));}
            let result=vm.time_value("System.DateTime",day+i64::from(h)*HOUR+i64::from(m)*MINUTE+i64::from(s)*SECOND+i64::from(ms)*10000,0,0);
            input_ticks(vm,receiver,&result)?;result
        }
        "AddMonths"=>solar_add_months(vm,receiver,&a[0],a[1].as_i32()?)?,
        // GregorianCalendarHelper.AddYears calls its own AddMonths, bypassing a
        // derived Calendar override. The base Calendar.AddWeeks stays virtual.
        "AddYears"=>solar_add_months(vm,receiver,&a[0],a[1].as_i32()?.wrapping_mul(12))?,
        "AddWeeks"=>virtual_call(vm,receiver,"AddDays",&["System.DateTime","System.Int32"],"System.DateTime",&[a[0].clone(),Value::I32(a[1].as_i32()?.wrapping_mul(7))])?,
        "AddMilliseconds"|"AddDays"|"AddHours"|"AddMinutes"|"AddSeconds"=>{
            let amount=if parameters[1]=="System.Double"{let Value::F64(n)=a[1]else{return Err(invalid("Calendar double argument").into());};n}else{f64::from(a[1].as_i32()?)};
            let scale=match name{"AddDays"=>86_400_000.0,"AddHours"=>3_600_000.0,"AddMinutes"=>60_000.0,"AddSeconds"=>1000.0,_=>1.0};
            add_milliseconds(vm,receiver,&a[0],amount,scale)?
        }
        "GetWeekOfYear"=>{let t=input_ticks(vm,receiver,&a[0])?;let rule=a[1].as_i32()?;let first=a[2].as_i32()?;if !(0..=6).contains(&first){return Err(parameter(vm,"firstDayOfWeek"));}if !(0..=2).contains(&rule){return Err(parameter(vm,"rule"));}Value::I32(week_number(t,rule,first)?)}
        _=>return Err(unsupported(method)),
    };Ok(Some(value))
}
