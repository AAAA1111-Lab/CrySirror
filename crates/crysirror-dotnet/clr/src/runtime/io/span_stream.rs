// SPDX-License-Identifier: MPL-2.0
//! Byte-span overloads on intrinsic streams. Keep partial reads visible
//! on EOF, and take one snapshot when a stream aliases its own buffer.
use super::*;

impl Runtime {
    pub(super) fn io_span_transfer(
        &mut self,
        stream: ObjectRef,
        e: &ExternalMethod,
        args: &[Value],
    ) -> VmResult<Option<Value>> {
        let sig = &e.signature;
        if sig.explicit_this
            || sig.generic_arity != 0
            || sig.sentinel.is_some()
            || sig.calling_convention != 0
            || args.len() != sig.params.len() + 1
            || !matches!(
                (e.name.as_str(), sig.params.as_slice(), &sig.return_type),
                ("ReadAtLeast", [_, TypeSig::I4, TypeSig::Bool], TypeSig::I4)
                    | ("ReadExactly" | "Write", [_], TypeSig::Void)
                    | ("Read", [_], TypeSig::I4)
            )
        {
            return Err(unsupported(e));
        }
        let write = e.name == "Write";
        let name = if write {
            "System.ReadOnlySpan`1"
        } else {
            "System.Span`1"
        };
        let expected = self.resolve_sig(
            e.assembly,
            &sig.params[0],
            &e.owner.generic_args,
            &e.method_args,
        )?;
        let span = &args[1];
        let (ty, owner, start, length) = self.span_parts(span)?;
        if ty != expected
            || self.base_type_name(&ty)? != name
            || ty.generic_args != [TypeHandle::builtin(5)]
        {
            return Err(unsupported(e));
        }
        self.span_validate(span)?;
        let capacity = length as usize;
        if write {
            let bytes = if let Value::Object(_) = owner {
                self.io_byte_range(&owner, start as usize, capacity)?
            } else {
                let mut bytes = Vec::new();
                bytes
                    .try_reserve_exact(capacity)
                    .map_err(|_| managed("System.OutOfMemoryException", "span write"))?;
                for i in 0..length {
                    let address = self.span_element_address(span, i)?;
                    bytes.push(self.deref(&Value::ByRef(address))?.as_i32()? as u8);
                }
                bytes
            };
            self.io_stream_write(stream, &bytes)?;
            return Ok(None);
        }

        let exact = e.name == "ReadExactly";
        let single = e.name == "Read";
        let (minimum, throw_eof) = if e.name == "ReadAtLeast" {
            let n = args[2].as_i32()?;
            if n < 0 || n > length {
                return Err(self.completion_parameter_error(
                    "System.ArgumentOutOfRangeException",
                    "minimumBytes",
                ));
            }
            (n as usize, args[3].as_i32()? != 0)
        } else {
            (capacity, exact)
        };
        let mut done = 0;
        // A regular Read issues one request even for an empty buffer.
        // ReadAtLeast asks for all remaining space, not just the minimum.
        while single || done < minimum {
            let block = self.io_stream_read(stream, capacity - done)?;
            if block.is_empty() {
                if throw_eof {
                    return Err(managed(
                        "System.IO.EndOfStreamException",
                        "Unable to read beyond the end of the stream.",
                    )
                    .into());
                }
                break;
            }
            if let Value::Object(buffer) = owner {
                self.io_write_array(buffer, start as usize + done, &block)?;
            } else {
                for (index, chunk) in block.chunks(1024).enumerate() {
                    let values: Vec<_> = chunk.iter().map(|&b| Value::I32(i32::from(b))).collect();
                    self.span_write_values(span, done + index * 1024, &values)?;
                }
            }
            done += block.len();
            if single {
                break;
            }
        }
        Ok((!exact).then_some(Value::I32(done as i32)))
    }
}
