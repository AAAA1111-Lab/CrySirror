use super::*;
fn current(vm:&Runtime,r:&Value)->Result<Value>{reader::underlying(vm,r)?.ok_or_else(||xml_error("The XML reader has no current element."))}
fn attribute(vm:&Runtime,node:&Value,name:&str,ns:&str)->Result<Option<String>>{
    for a in values(vm,&get(vm,node,ATTRIBUTES)?)?{
        if text(vm,&get(vm,&a,LOCAL)?)?==name&&text(vm,&get(vm,&a,NAMESPACE)?)?==ns{return Ok(Some(text(vm,&get(vm,&a,TEXT)?)?));}
    }Ok(None)
}
fn matches(vm:&Runtime,r:&Value,element:&Element)->Result<bool>{
    if reader::kind(vm,r)?!=1{return Ok(false);}
    let n=current(vm,r)?;Ok(text(vm,&get(vm,&n,LOCAL)?)?==element.name&&text(vm,&get(vm,&n,NAMESPACE)?)?==element.ns)
}
fn skip(vm:&mut Runtime,r:&Value)->VmResult<()>{
    if reader::kind(vm,r)?!=1{reader::read(vm,r)?;return Ok(());}
    let n=current(vm,r)?;let empty=int(vm,&n,EMPTY)?!=0;let depth=int(vm,&n,DEPTH)?;
    if !empty{while reader::read(vm,r)?{let n=current(vm,r)?;if reader::kind(vm,r)?==15&&int(vm,&n,DEPTH)?==depth{break;}}}
    reader::read(vm,r)?;Ok(())
}
fn type_attribute(vm:&Runtime,node:&Value,plan_node:&Node)->VmResult<()>{
    let Some(value)=attribute(vm,node,"type",XSI)?else{return Ok(());};
    let value=value.trim_matches([' ','\t','\r','\n']);
    let (prefix,local)=value.split_once(':').unwrap_or(("",value));
    if !parser::valid_name(local,true)||!prefix.is_empty()&&!parser::valid_name(prefix,true){return Err(xml_error("Invalid xsi:type QName.").into());}
    let mut ns=if prefix=="xml"{Some(parser::XML.to_owned())}else{None};
    for pair in values(vm,&get(vm,node,NAMESPACES)?)?.chunks_exact(2){if text(vm,&pair[0])?==prefix{ns=Some(text(vm,&pair[1])?);}}
    if ns.is_none()&&!prefix.is_empty(){return Err(mapping("The xsi:type prefix has no namespace declaration.").into());}
    let ns=ns.unwrap_or_default();
    let expected_ns=if matches!(plan_node.kind,Kind::Scalar)&&plan_node.name!="char"{XSD}else{&plan_node.ns};
    if local!=plan_node.name||ns!=expected_ns{return Err(mapping("The specified xsi:type was not recognized.").into());}Ok(())
}
fn array(vm:&mut Runtime,ty:&TypeHandle,elements:Vec<Value>)->Result<Value>{
    let (element,rank)=vm.array_types.get(ty).cloned().ok_or_else(||invalid("XML array mapping identity"))?;
    if rank!=1||!vm.is_vector_type(ty){return Err(invalid("XML mapped array is not a vector"));}
    Ok(Value::Object(vm.make_array(element,elements)?))
}
fn read_array(vm:&mut Runtime,plan:&Plan,r:&Value,node:&Node,item:&Element,depth:usize)->VmResult<Value>{
    let start=current(vm,r)?;let empty=int(vm,&start,EMPTY)?!=0;
    let mut elements=Vec::new();
    reader::read(vm,r)?;
    if !empty {
        loop{
            let kind=reader::move_content(vm,r)?;
            if kind==15{reader::read(vm,r)?;break;}
            if kind==0{return Err(xml_error("Unexpected end of XML array.").into());}
            if kind==1&&matches(vm,r,item)?{
                reserve(vm,&mut elements,1)?;
                let value=element(vm,plan,r,item,None,depth+1)?;vm.transient_roots.push(value.clone());elements.push(value);safe_point(vm)?;
            }else{skip(vm,r)?;}
        }
    }
    Ok(array(vm,&node.ty,elements)?)
}
fn read_object(vm:&mut Runtime,plan:&Plan,r:&Value,node:&Node,constructor:&MethodHandle,members:&[Member],ordered:bool,depth:usize)->VmResult<Value>{
    let start=current(vm,r)?;let empty=int(vm,&start,EMPTY)?!=0;
    // A managed constructor or setter can close/advance its captured reader.
    // The reader's mutable current-node/stack edges cannot root this snapshot.
    vm.transient_roots.push(start.clone());
    let value=Value::Object(vm.new_object(&node.ty)?);vm.transient_roots.push(value.clone());
    vm.invoke_managed(constructor.clone(),vec![value.clone()])?;
    // Attribute setters see the real reader positioned on each attribute, in
    // document order. A callback may move that cursor or close the reader.
    loop {
        if reader::underlying(vm,r)?.as_ref()!=Some(&start){return Err(xml_error("The XML reader moved from the object start element during a callback.").into());}
        let index=int(vm,r,ATTRIBUTE)?.saturating_add(1) as usize;
        let attributes=values(vm,&get(vm,&start,ATTRIBUTES)?)?;
        let Some(attribute)=attributes.get(index)else{break;};
        work(vm,members.len().saturating_add(1))?;
        set(vm,r,ATTRIBUTE,Value::I32(index as i32))?;
        set(vm,r,ATTRIBUTE_TEXT,Value::I32(0))?;
        set(vm,r,VALUE_POSITION,Value::I32(0))?;
        set(vm,r,CHUNK_FAILED,Value::I32(0))?;
        let local=text(vm,&get(vm,attribute,LOCAL)?)?;
        let ns=text(vm,&get(vm,attribute,NAMESPACE)?)?;
        if let Some(member)=members.iter().find(|m|m.attribute&&m.element.name==local&&m.element.ns==ns){
            let text=text(vm,&get(vm,attribute,TEXT)?)?;
            let mark=vm.transient_roots.len();
            let outcome=(||{let parsed=scalar::parse(vm,&plan.nodes[member.element.node],&text)?;vm.transient_roots.push(parsed.clone());metadata::write_member(vm,&value,member,parsed)})();
            vm.transient_roots.truncate(mark);outcome?;safe_point(vm)?;
        }
    }
    set(vm,r,ATTRIBUTE,Value::I32(-1))?;
    set(vm,r,ATTRIBUTE_TEXT,Value::I32(0))?;
    set(vm,r,VALUE_POSITION,Value::I32(0))?;
    set(vm,r,CHUNK_FAILED,Value::I32(0))?;
    // Root remains traced by the serializer operation while real constructor
    // and setter callbacks can collect or reenter the interpreter.
    let mut assigned=vec![false;members.len()];
    let mut flat:Vec<Vec<Value>>=(0..members.len()).map(|_|Vec::new()).collect();
    let mut sequence=0usize;
    reader::read(vm,r)?;
    if !empty {
        loop{
            let kind=reader::move_content(vm,r)?;
            if kind==15{reader::read(vm,r)?;break;}
            if kind==0{return Err(xml_error("Unexpected end of XML object.").into());}
            let mut selected=None;
            if kind==1{
                if ordered{
                    while sequence<members.len(){
                        let m=&members[sequence];
                        if m.attribute{sequence+=1;continue;}
                        let mapping=if m.flat{m.item.as_ref().unwrap()}else{&m.element};
                        if matches(vm,r,mapping)?&&!assigned[sequence]{selected=Some(sequence);if !m.flat{sequence+=1;}break;}
                        sequence+=1;
                    }
                }else{
                    for (i,m) in members.iter().enumerate(){
                        work(vm,1)?;
                        if m.attribute||assigned[i]{continue;}
                        let mapping=if m.flat{m.item.as_ref().unwrap()}else{&m.element};
                        if matches(vm,r,mapping)?{selected=Some(i);break;}
                    }
                }
            }
            if let Some(index)=selected{
                let member=&members[index];
                if member.flat{
                    reserve(vm,&mut flat[index],1)?;
                    let child=element(vm,plan,r,member.item.as_ref().unwrap(),None,depth+1)?;
                    vm.transient_roots.push(child.clone());flat[index].push(child);
                }else{
                    let mark=vm.transient_roots.len();
                    let outcome=(||{
                        let child=element(vm,plan,r,&member.element,member.item.as_ref(),depth+1)?;
                        vm.transient_roots.push(child.clone());metadata::write_member(vm,&value,member,child)
                    })();
                    vm.transient_roots.truncate(mark);outcome?;assigned[index]=true;
                }
                safe_point(vm)?;
            }else{skip(vm,r)?;}
        }
    }
    for (index,member) in members.iter().enumerate(){
        if member.flat&&!flat[index].is_empty(){
            let mark=vm.transient_roots.len();
            let array=array(vm,&member.ty,std::mem::take(&mut flat[index]))?;vm.transient_roots.push(array.clone());
            let result=metadata::write_member(vm,&value,member,array);vm.transient_roots.truncate(mark);result?;
        }
    }
    Ok(value)
}
fn element(vm:&mut Runtime,plan:&Plan,r:&Value,mapping:&Element,item_override:Option<&Element>,depth:usize)->VmResult<Value>{
    native_scope(vm, |vm| element_body(vm,plan,r,mapping,item_override,depth))
}
fn element_body(vm:&mut Runtime,plan:&Plan,r:&Value,mapping:&Element,item_override:Option<&Element>,depth:usize)->VmResult<Value>{
    work(vm,1)?;
    if depth>=vm.config.max_frames{return Err(Error::ResourceLimit("XmlSerializer graph depth exceeds the configured frame budget".into()).into());}
    if !matches(vm,r,mapping)?{return Err(mapping_error().into());}
    let mark=vm.transient_roots.len();
    let result=(||{
        let original=&plan.nodes[mapping.node];
        let node=match original.kind{Kind::Nullable(inner)=>&plan.nodes[inner],_=>original};
        let start=current(vm,r)?;
        if matches!(node.kind,Kind::Object{..}){type_attribute(vm,&start,node)?;}
        let nil=attribute(vm,&start,"nil",XSI)?;
        let is_nil=if mapping.nullable{match nil.as_deref().map(|s|s.trim_matches([' ','\t','\r','\n'])){Some("true"|"1")=>true,Some("false"|"0")|None=>false,Some(_)=>return Err(managed("System.FormatException","Invalid xsi:nil value.").into())}}else{false};
        if is_nil&&mapping.nullable{
            skip(vm,r)?;
            if matches!(original.kind,Kind::Nullable(_)){return Ok(vm.nullable_value(&original.ty,None)?);}
            return Ok(Value::Null);
        }
        let value=match &node.kind{
            Kind::Scalar|Kind::Enumeration{..}=>{let content=reader::content_string(vm,r,true)?;scalar::parse(vm,node,&content)?}
            Kind::Array(item)=>read_array(vm,plan,r,node,item_override.unwrap_or(item),depth)?,
            Kind::Object{constructor,members,ordered}=>read_object(vm,plan,r,node,constructor,members,*ordered,depth)?,
            _=>return Err(invalid("incomplete XML deserializer plan").into()),
        };
        if matches!(original.kind,Kind::Nullable(_)){Ok(vm.nullable_value(&original.ty,Some(value))?)}else{Ok(value)}
    })();
    vm.transient_roots.truncate(mark);result
}
fn mapping_error()->Error{mapping("The XML root element was not expected.")}
pub(super) fn document(vm:&mut Runtime,plan:&Plan,r:&Value)->VmResult<Value>{
    if reader::move_content(vm,r)?==0{return Ok(Value::Null);}
    let value=element(vm,plan,r,&plan.root,None,0)?;
    vm.transient_roots.push(value.clone());
    Ok(vm.box_for_type(value,&plan.nodes[plan.root.node].ty)?)
}
