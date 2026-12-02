//! Bounded RFC 9636 TZif reader and POSIX continuation rules.
//! No process-global libc timezone state is consulted or mutated.
use super::*;

pub(super) const MAX_FILE: usize = 1024 * 1024;
const MAX_TRANSITIONS: usize = 32768;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Kind { pub offset: i32, pub daylight: bool }

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Table {
    pub transitions: Vec<(i64, u8)>,
    pub kinds: Vec<Kind>,
    pub future: Option<Posix>,
    base_offset: i32,
}

fn bad(message: &str) -> Error {
    managed("System.InvalidTimeZoneException", message)
}

#[derive(Clone, Copy)]
struct Header { version: u8, universal: usize, standard: usize, leap: usize,
    times: usize, kinds: usize, chars: usize }

fn header(data: &[u8], start: usize) -> Result<Header> {
    let h = data.get(start..start.checked_add(44).ok_or_else(||bad("TZif size overflow"))?)
        .ok_or_else(||bad("Truncated TZif header"))?;
    if &h[..4] != b"TZif" || !matches!(h[4], 0 | b'2' | b'3' | b'4') {
        return Err(bad("Unsupported TZif signature or version"));
    }
    let n = |at| u32::from_be_bytes(h[at..at+4].try_into().unwrap()) as usize;
    let result = Header {version:h[4],universal:n(20),standard:n(24),leap:n(28),times:n(32),kinds:n(36),chars:n(40)};
    if !(1..=256).contains(&result.kinds) || result.times>MAX_TRANSITIONS || result.chars>65536
        || result.chars==0 || result.leap>2048
        || (result.universal!=0 && result.universal!=result.kinds)
        || (result.standard!=0 && result.standard!=result.kinds) {
        return Err(bad("Invalid or excessive TZif counts"));
    }
    Ok(result)
}

fn block_size(h: Header, width: usize) -> Result<usize> {
    h.times.checked_mul(width+1).and_then(|n|n.checked_add(h.kinds*6))
        .and_then(|n|n.checked_add(h.chars)).and_then(|n|n.checked_add(h.leap*(width+4)))
        .and_then(|n|n.checked_add(h.standard+h.universal)).ok_or_else(||bad("TZif size overflow"))
}

pub(super) fn parse(data: &[u8]) -> Result<Table> {
    if data.len()>MAX_FILE { return Err(bad("TZif image exceeds the bounded reader profile")); }
    let first=header(data,0)?;
    let (h,start,width) = if first.version==0 {(first,44,4)} else {
        let second=44usize.checked_add(block_size(first,4)?).ok_or_else(||bad("TZif size overflow"))?;
        let h=header(data,second)?;
        if h.version!=first.version {return Err(bad("Inconsistent TZif header versions"));}
        (h,second+44,8)
    };
    let length=block_size(h,width)?;
    let end=start.checked_add(length).ok_or_else(||bad("TZif size overflow"))?;
    let block=data.get(start..end).ok_or_else(||bad("Truncated TZif data block"))?;
    // CLR DateTime has no leap-second representation; right/ images must not
    // silently enter a UTC-timescale table with different transition epochs.
    if h.leap!=0 {return Err(Error::Unsupported("TZif leap-second tables require a distinct time-scale profile".into()));}
    let mut transitions=Vec::new();transitions.try_reserve_exact(h.times).map_err(|e|Error::ResourceLimit(e.to_string()))?;
    for i in 0..h.times {
        let p=i*width;
        let at=if width==4{i64::from(i32::from_be_bytes(block[p..p+4].try_into().unwrap()))}
            else{i64::from_be_bytes(block[p..p+8].try_into().unwrap())};
        if transitions.last().is_some_and(|&(previous,_)|previous>=at) {return Err(bad("TZif transitions are not strictly ordered"));}
        let index=block[h.times*width+i];
        if usize::from(index)>=h.kinds{return Err(bad("TZif transition type index is out of range"));}
        transitions.push((at,index));
    }
    let mut kinds=Vec::new();kinds.try_reserve_exact(h.kinds).map_err(|e|Error::ResourceLimit(e.to_string()))?;
    let p=h.times*(width+1);
    let chars=&block[p+h.kinds*6..p+h.kinds*6+h.chars];
    for i in 0..h.kinds {
        let q=p+i*6;
        let seconds=i32::from_be_bytes(block[q..q+4].try_into().unwrap());
        if !(-89999..=93599).contains(&seconds)||block[q+4]>1{return Err(bad("Invalid TZif UTC offset or daylight flag"));}
        let name=usize::from(block[q+5]);
        if name>=chars.len()||!chars[name..].contains(&0){return Err(bad("Invalid TZif abbreviation index"));}
        kinds.push(Kind{offset:seconds,daylight:block[q+4]!=0});
    }
    let flags=p+h.kinds*6+h.chars;
    if block[flags..].iter().any(|b|*b>1){return Err(bad("Invalid TZif standard/universal flags"));}
    let future=if width==8 {
        let footer=data.get(end..).ok_or_else(||bad("Missing TZif footer"))?;
        if footer.len()<2||footer[0]!=b'\n'||footer[footer.len()-1]!=b'\n'
            ||footer[1..footer.len()-1].contains(&b'\n'){return Err(bad("Malformed TZif footer"));}
        if footer.len()==2{None}else{Some(Posix::parse(&footer[1..footer.len()-1])?)}
    }else{
        if data.len()!=end{return Err(bad("Trailing data in a version-one TZif image"));}
        None
    };
    let now=(utc_now()?-UNIX_TICKS).div_euclid(SECOND);
    let current=if transitions.is_empty(){kinds.iter().rev().find(|k|!k.daylight).copied()}
        else{transitions.iter().rev().filter(|(at,_)|*at<=now).map(|(_,i)|kinds[usize::from(*i)]).find(|k|!k.daylight)};
    let base_offset=current.map_or(0,|kind|kind.offset/60).clamp(-840,840);
    for kind in &mut kinds{
        // CoreCLR quantizes the adjustment relative to today's base offset.
        // Its historical TimeSpan(Hours,Minutes,0) path also discards days
        // when the raw delta contains sub-minute seconds (notably Apia).
        let delta=kind.offset-base_offset*60;
        let minutes=if delta%60==0{delta/60}else{(delta/3600%24)*60+delta/60%60};
        kind.offset=(base_offset+minutes).clamp(-840,840);
    }
    Ok(Table{transitions,kinds,future,base_offset})
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DayRule { Julian(u16), Ordinal(u16), Month(u8,u8,u8) }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rule { day: DayRule, seconds: i32 }
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Posix { standard: Kind, daylight: Option<Kind>, start: Rule, end: Rule }

struct Cursor<'a>{text:&'a[u8],at:usize}
impl Cursor<'_>{
    fn peek(&self)->Option<u8>{self.text.get(self.at).copied()}
    fn take(&mut self,b:u8)->bool{if self.peek()==Some(b){self.at+=1;true}else{false}}
    fn number(&mut self)->Result<i32>{
        let start=self.at;let mut n=0i32;
        while let Some(b'0'..=b'9')=self.peek(){n=n.checked_mul(10).and_then(|n|n.checked_add(i32::from(self.text[self.at]-b'0'))).ok_or_else(||bad("POSIX timezone number overflow"))?;self.at+=1;}
        if self.at==start{Err(bad("Missing POSIX timezone number"))}else{Ok(n)}
    }
    fn name(&mut self)->Result<()> {
        let start=self.at;
        if self.take(b'<') {
            let first=self.at;
            while self.peek().is_some_and(|c|c.is_ascii_alphanumeric()||matches!(c,b'+'|b'-')){self.at+=1;}
            if self.at-first<3||!self.take(b'>'){return Err(bad("Malformed POSIX timezone quoted name"));}
        }else{
            while self.peek().is_some_and(|c|c.is_ascii_alphabetic()){self.at+=1;}
            if self.at-start<3{return Err(bad("Malformed POSIX timezone name"));}
        }
        Ok(())
    }
    fn clock(&mut self,maximum:i32)->Result<i32>{
        let negative=self.take(b'-');if !negative{self.take(b'+');}
        let hours=self.number()?;let mut minutes=0;let mut seconds=0;
        if self.take(b':'){minutes=self.number()?;if self.take(b':'){seconds=self.number()?;}}
        if hours>maximum||minutes>59||seconds>59{return Err(bad("POSIX timezone clock is out of range"));}
        let n=hours*3600+minutes*60+seconds;Ok(if negative{-n}else{n})
    }
    fn rule(&mut self)->Result<Rule>{
        let day=if self.take(b'M'){
            let m=self.number()?;if !self.take(b'.'){return Err(bad("Malformed POSIX month rule"));}
            let w=self.number()?;if !self.take(b'.'){return Err(bad("Malformed POSIX week rule"));}
            let d=self.number()?;
            if !(1..=12).contains(&m)||!(1..=5).contains(&w)||!(0..=6).contains(&d){return Err(bad("POSIX month rule out of range"));}
            DayRule::Month(m as u8,w as u8,d as u8)
        }else if self.take(b'J'){
            let n=self.number()?;if !(1..=365).contains(&n){return Err(bad("POSIX Julian rule out of range"));}DayRule::Julian(n as u16)
        }else{let n=self.number()?;if !(0..=365).contains(&n){return Err(bad("POSIX ordinal rule out of range"));}DayRule::Ordinal(n as u16)};
        let seconds=if self.take(b'/'){self.clock(167)?}else{7200};
        Ok(Rule{day,seconds})
    }
}

impl Posix {
    pub(super) fn parse(text:&[u8])->Result<Self>{
        if text.len()>1024||!text.is_ascii(){return Err(bad("POSIX timezone footer exceeds its ASCII profile"));}
        let mut c=Cursor{text,at:0};c.name()?;
        let standard=Kind{offset:(-c.clock(24)?/60).clamp(-840,840),daylight:false};
        let empty=Rule{day:DayRule::Ordinal(0),seconds:0};
        if c.at==text.len(){return Ok(Self{standard,daylight:None,start:empty,end:empty});}
        c.name()?;
        let offset=if c.peek()!=Some(b','){-c.clock(24)?/60}else{standard.offset+60};
        if !(-840..=840).contains(&offset){return Err(bad("POSIX daylight offset exceeds TimeZoneInfo limits"));}
        if !c.take(b','){return Err(bad("POSIX daylight timezone requires explicit transition rules"));}
        let start=c.rule()?;if !c.take(b','){return Err(bad("Missing POSIX end transition"));}
        let end=c.rule()?;if c.at!=text.len(){return Err(bad("Trailing POSIX timezone text"));}
        Ok(Self{standard,daylight:Some(Kind{offset,daylight:true}),start,end})
    }
    fn occurrence(rule:Rule,year:i32,offset:i32)->i64{
        let days=match rule.day{
            DayRule::Ordinal(n)=>i64::from(n),
            DayRule::Julian(n)=>i64::from(n)-1+i64::from(leap(year)&&n>=60),
            DayRule::Month(month,week,weekday)=>{
                let first=date_ticks(year,i32::from(month),1).unwrap()/DAY;
                let dow=(first+1)%7;
                let mut day=(i64::from(weekday)-dow).rem_euclid(7)+1+7*i64::from(week-1);
                let total=i64::from(month_days(year,i32::from(month)).unwrap());
                if day>total{day-=7;}
                first-days_before_year(year)+day-1
            }
        };
        (days_before_year(year)+days)*86400-UNIX_TICKS/SECOND+i64::from(rule.seconds)-i64::from(offset)*60
    }
    fn at(&self,seconds:i64)->Kind {
        let Some(daylight)=self.daylight else{return self.standard};
        let raw=i128::from(seconds)*i128::from(SECOND)+i128::from(UNIX_TICKS);
        let ticks=raw.clamp(0,i128::from(MAX_DATE)) as i64;
        let year=date_parts(ticks).unwrap().0;
        let start=Self::occurrence(self.start,year,self.standard.offset);
        let end=Self::occurrence(self.end,year,daylight.offset);
        let active=if start<end{seconds>=start&&seconds<end}else{seconds>=start||seconds<end};
        if active{daylight}else{self.standard}
    }
}

impl Table {
    pub(super) fn fixed(offset:i32)->Self{Self{transitions:Vec::new(),kinds:vec![Kind{offset,daylight:false}],future:None,base_offset:offset}}
    pub(super) fn base(&self)->i32{
        self.base_offset
    }
    pub(super) fn at(&self,seconds:i64)->Kind{
        if self.transitions.last().is_none_or(|last|seconds>last.0){if let Some(rule)=&self.future{return rule.at(seconds);}}
        let index=self.transitions.partition_point(|(at,_)|*at<=seconds);
        let kind=if index==0{self.kinds.iter().position(|kind|!kind.daylight).unwrap_or(0)}else{usize::from(self.transitions[index-1].1)};
        self.kinds[kind]
    }
    pub(super) fn candidates(&self,wall:i64)->Vec<Kind>{
        let seconds=(wall-UNIX_TICKS).div_euclid(SECOND);
        let mut offsets=Vec::new();
        for kind in &self.kinds{if !offsets.contains(&kind.offset){offsets.push(kind.offset);}}
        if let Some(rule)=&self.future{for kind in [Some(rule.standard),rule.daylight].into_iter().flatten(){if !offsets.contains(&kind.offset){offsets.push(kind.offset);}}}
        let mut found=Vec::new();
        for offset in offsets{let actual=self.at(seconds-i64::from(offset)*60);if actual.offset==offset{found.push(actual);}}
        found.sort_by_key(|kind|kind.offset);found
    }
    pub(super) fn wall(&self,ticks:i64,prefer_daylight:bool)->Kind{
        let candidates=self.candidates(ticks);
        if let Some(kind)=candidates.iter().find(|kind|kind.daylight==prefer_daylight){return *kind;}
        if let Some(kind)=candidates.first(){return *kind;}
        // A skipped wall time uses the adjacent standard offset for APIs that
        // deliberately suppress invalid-time errors (DateTime.ToUniversalTime).
        let wall=(ticks-UNIX_TICKS).div_euclid(SECOND);
        let before=self.at(wall-i64::from(self.base())*60-86400);
        let after=self.at(wall-i64::from(self.base())*60+86400);
        if !before.daylight{before}else if !after.daylight{after}else{Kind{offset:self.base(),daylight:false}}
    }
    pub(super) fn ambiguous_offsets(&self,wall:i64)->Vec<Kind>{
        // The frozen CoreCLR Unix profile builds historical AdjustmentRules
        // ending at transition-1 tick. Its public ambiguity query consequently
        // shifts positive-DST overlaps one tick earlier. UTC/wall conversion
        // keeps the actual transition boundaries. POSIX future rules do not
        // use these historical interval endpoints and retain normal bounds.
        let seconds=(wall-UNIX_TICKS).div_euclid(SECOND);
        let first=self.transitions.partition_point(|(at,_)|*at<seconds-14*3600-1);
        for index in first..self.transitions.len(){
            let (at,kind)=self.transitions[index];if at>seconds+14*3600+1{break;}
            let before=if index==0{*self.kinds.iter().find(|kind|!kind.daylight).unwrap_or(&self.kinds[0])}else{self.kinds[usize::from(self.transitions[index-1].1)]};
            let after=self.kinds[usize::from(kind)];
            if before.daylight&&!after.daylight&&before.offset>after.offset{
                let transition=i128::from(at)*i128::from(SECOND)+i128::from(UNIX_TICKS);
                let start=transition+i128::from(after.offset)*i128::from(MINUTE);
                let end=transition+i128::from(before.offset)*i128::from(MINUTE);
                let wall=i128::from(wall);
                if wall>=start-1&&wall<end{
                    if wall>=end-1{return Vec::new();}
                    return vec![after,before];
                }
            }
        }
        let candidates=self.candidates(wall);
        if candidates.len()>1{candidates}else{Vec::new()}
    }
    pub(super) fn supports_dst(&self)->bool{
        // CLR reports the presence of historical adjustment rules here, even
        // when those rules only change the standard offset (Abidjan/Pitcairn).
        !self.transitions.is_empty()||self.future.as_ref().is_some_and(|p|p.daylight.is_some())
    }
    pub(super) fn same_rules(&self,other:&Self)->bool{
        if self.base()!=other.base()||self.supports_dst()!=other.supports_dst(){return false;}
        // A POSIX fixed-offset footer does not create CLR AdjustmentRule
        // objects. UTC, Etc/UTC and a custom fixed UTC therefore share rules.
        !self.supports_dst()||self==other
    }
    pub(super) fn bytes(&self)->usize{self.transitions.len()*std::mem::size_of::<(i64,u8)>()+self.kinds.len()*std::mem::size_of::<Kind>()+std::mem::size_of::<Self>()}
}

#[cfg(test)]
mod tests {
    use super::*;
    fn instant(y:i32,m:i32,d:i32,h:i32)->i64{(date_ticks(y,m,d).unwrap()+i64::from(h)*HOUR-UNIX_TICKS)/SECOND}
    #[test]fn northern_and_southern_posix_rules(){
        let north=Posix::parse(b"EST5EDT,M3.2.0,M11.1.0").unwrap();
        assert_eq!(north.at(instant(2050,1,1,0)).offset,-300);
        assert_eq!(north.at(instant(2050,7,1,0)).offset,-240);
        let south=Posix::parse(b"<+1030>-10:30<+11>-11,M10.1.0,M4.1.0").unwrap();
        assert_eq!(south.at(instant(2050,1,1,0)).offset,660);
        assert_eq!(south.at(instant(2050,7,1,0)).offset,630);
    }
    #[test]fn posix_rejects_malformed_and_unbounded_counts(){
        for s in ["", "ES5", "EST99999999999999999999", "EST5EDT", "EST5EDT,M13.1.0,M1.1.0", "EST5EDT,M3.0.0,M1.1.0", "EST5EDT,M3.1.7,M1.1.0", "EST5EDT,J0,J366", "EST5EDT,0/168,365", "EST5EDT,M3.1.0,M10.1.0junk"]{assert!(Posix::parse(s.as_bytes()).is_err(),"{s}");}
    }
    #[test]fn truncated_and_mutated_tzif_are_errors(){
        let data=include_bytes!("../../../../tests/fixtures/dev36-zones/America_New_York.tzif");
        for n in 0..data.len(){assert!(parse(&data[..n]).is_err(),"accepted truncated image {n}");}
        let table=parse(data).unwrap();assert!(table.supports_dst());assert_eq!(table.base(),-300);
        for at in [20usize,24,28,32,36,40]{let mut bad_data=data.to_vec();bad_data[at..at+4].fill(255);assert!(parse(&bad_data).is_err());}
    }
    #[test]fn gaps_folds_and_future_are_distinguished(){
        let table=parse(include_bytes!("../../../../tests/fixtures/dev36-zones/America_New_York.tzif")).unwrap();
        let gap=date_ticks(2024,3,10).unwrap()+2*HOUR+30*MINUTE;
        let fold=date_ticks(2024,11,3).unwrap()+HOUR+30*MINUTE;
        assert!(table.candidates(gap).is_empty());assert_eq!(table.wall(gap,false).offset,-300);
        assert_eq!(table.candidates(fold).len(),2);assert_eq!(table.wall(fold,false).offset,-300);assert_eq!(table.wall(fold,true).offset,-240);
        assert_eq!(table.at(instant(2050,7,1,0)).offset,-240);
    }
    #[test]fn historical_ambiguity_queries_keep_the_independent_clr_tick_boundary(){
        let table=parse(include_bytes!("../../../../tests/fixtures/dev36-zones/America_New_York.tzif")).unwrap();
        let start=date_ticks(2024,11,3).unwrap()+HOUR;
        assert_eq!(table.candidates(start-1).len(),1);
        assert_eq!(table.ambiguous_offsets(start-1).len(),2);
        assert_eq!(table.candidates(start+HOUR-1).len(),2);
        assert!(table.ambiguous_offsets(start+HOUR-1).is_empty());
        let future=date_ticks(2050,11,6).unwrap()+HOUR;
        assert!(table.ambiguous_offsets(future-1).is_empty());
        assert_eq!(table.ambiguous_offsets(future+HOUR-1).len(),2);
    }
}
