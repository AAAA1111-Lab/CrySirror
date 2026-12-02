use super::*;
use crate::platform::Counter64;

// Shuffle exposes no seed or reproducible permutation contract. Keep its
// non-cryptographic generator independent of managed GC state and sample each
// Fisher-Yates choice without modulo bias. The counter also separates domains
// and concurrent enumerations whose clocks have equal resolution.
static SHUFFLE_SEED: Counter64 = Counter64::new(0x6a09_e667_f3bc_c909);
fn seed() -> u64 {
    let clock = crate::platform::system_time_now()
        .ok()
        .and_then(|now| now.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|n| n.as_nanos())
        .unwrap_or(0);
    SHUFFLE_SEED.wrapping_add(0x9e37_79b9_7f4a_7c15) ^ (clock as u64) ^ ((clock >> 64) as u64)
}
fn random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
fn choose(state: &mut u64, bound: usize) -> usize {
    let bound = bound as u64;
    let threshold = bound.wrapping_neg() % bound;
    loop {
        let value = random(state);
        if value >= threshold {
            return (value % bound) as usize;
        }
    }
}
impl Runtime {
    pub(super) fn linq_randomized_create(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
    ) -> VmResult<Value> {
        let (parameters, result) = self.linq_completion_shape(e, args)?;
        if e.method_args.len() != 1 {
            return Err(unsupported(e));
        }
        let input = e.method_args[0].clone();
        let sequence = self.linq_completion_sequence(&input);
        let array = self.compound_type(input.clone(), CompoundTypeKind::Vector)?;
        if args.len() != 1
            || result != sequence
            || !(parameters == [sequence.clone()] || e.name == "Reverse" && parameters == [array])
        {
            return Err(unsupported(e));
        }
        not_null(&args[0], "source")?;
        Ok(self.linq_plan(
            if e.name == "Shuffle" {
                SHUFFLE
            } else {
                super::super::advanced::REVERSE
            },
            input.clone(),
            input,
            vec![(SOURCE, args[0].clone())],
        )?)
    }
    pub(in crate::runtime::linq) fn linq_shuffle_source(
        &self,
        value: &Value,
    ) -> Result<Option<Value>> {
        let Value::Object(object) = value else {
            return Ok(None);
        };
        let ty = self.object_type_data(self.heap.get(*object)?);
        if !ty.is_builtin()
            || self.base_type_name(&ty)? != "UnityClr.LinqEnumerable`1"
            || self.linq_number(*object, OP)? != SHUFFLE
        {
            return Ok(None);
        }
        self.linq_get(*object, SOURCE).map(Some)
    }
    pub(super) fn linq_shuffle_array(&mut self, array: &Value, length: usize) -> VmResult<()> {
        let _root = self.heap.root(array.as_object()?)?;
        let mut state = seed();
        for end in (1..length).rev() {
            self.linq_work()?;
            let at = choose(&mut state, end + 1);
            let a = self.linq_at(array, at)?;
            let b = self.linq_at(array, end)?;
            self.linq_set(array, at, b)?;
            self.linq_set(array, end, a)?;
        }
        Ok(())
    }
    pub(super) fn linq_shuffle_next(
        &mut self,
        cursor: ObjectRef,
        plan: ObjectRef,
        input: &TypeHandle,
    ) -> VmResult<bool> {
        if self.linq_number(cursor, PHASE)? == 0 {
            let source = self.linq_get(plan, SOURCE)?;
            let (array, _) = self.linq_completion_buffer(source, input)?;
            self.linq_put(cursor, GROUPED_DATA, array.clone())?;
            let length = self.linq_len(&array)?;
            self.linq_shuffle_array(&array, length)?;
            self.linq_put(cursor, PHASE, Value::I32(1))?;
        }
        let array = self.linq_get(cursor, GROUPED_DATA)?;
        let index = self.linq_increment(cursor)? as usize;
        if index >= self.linq_len(&array)? {
            self.linq_cursor_dispose(cursor)?;
            return Ok(false);
        }
        let current = self.linq_at(&array, index)?;
        self.linq_yield(cursor, current)
    }
}
