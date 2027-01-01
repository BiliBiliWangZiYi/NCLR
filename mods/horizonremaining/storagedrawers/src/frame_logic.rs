use crate::compat::Stack as ItemStack;
use crate::menu_context::Context;
use crate::items as data;
use crate::framing::{accepts,material};
use std::{cell::RefCell,collections::BTreeMap};
thread_local!{static DRAGS:RefCell<BTreeMap<u128,(i32,Vec<i32>,ItemStack)>>=const{RefCell::new(BTreeMap::new())};}
pub(crate) fn clear(uuid:u128){DRAGS.with_borrow_mut(|d|d.remove(&uuid));}
pub(crate) fn drag_pending(uuid:u128)->bool{DRAGS.with_borrow(|drags|drags.contains_key(&uuid))}
pub(crate) fn handle(game:&Context<'_>, uuid:u128, slot:i32,button:i32,mode:i32,creative:bool,
    mut v:Vec<Option<ItemStack>>,mut inv:Vec<Option<ItemStack>>,mut cursor:Option<ItemStack>,mut offhand:Option<ItemStack>)
    ->(Vec<Option<ItemStack>>,Vec<Option<ItemStack>>,Option<ItemStack>,Option<ItemStack>,Vec<ItemStack>){
    let max=|s:&ItemStack|game.stack_max_size(s);let mut drops=Vec::new();
    let initial_target = v[0].clone();
    let drag=DRAGS.with_borrow_mut(|d|d.remove(&uuid));
    let mut action=mode;let mut clicked=slot;let mut mouse=button;
    if mode!=5&&drag.is_some(){action=-1;}
    if mode==5{
        let (stage,kind)=(button&3,(button>>2)&3);action=-1;
        if stage==0&&drag.is_none()&&matches!(kind,0|1|2)&&(kind<2||creative){if let Some(s)=cursor.clone(){DRAGS.with_borrow_mut(|d|{d.insert(uuid,(kind,Vec::new(),s));});}}
        else if stage==1{if let Some((ty,mut slots,source))=drag.filter(|(ty,_,s)|*ty==kind&&cursor.as_ref()==Some(s)){
            if !slots.contains(&slot)&&(kind==2||source.count as usize>slots.len())&&can_put(game,&v,&inv,slot,&source){slots.push(slot);}
            DRAGS.with_borrow_mut(|d|{d.insert(uuid,(ty,slots,source));});
        }}else if stage==2{if let Some((_,slots,source))=drag.filter(|(ty,_,s)|*ty==kind&&cursor.as_ref()==Some(s)){
            if slots.len()==1&&kind<2{action=0;clicked=slots[0];mouse=kind;}
            else if !slots.is_empty(){let each=if kind==0{source.count/slots.len()as u32}else if kind==1{1}else{max(&source)};let mut left=source.count;
                for slot in slots{let amount=if kind==2{each}else{each.min(left)};let put=put(game,&mut v,&mut inv,slot,&source,amount);if kind!=2{left=left.saturating_sub(put);}}
                let mut source=source;source.count=left;cursor=(left>0).then_some(source);
            }
        }}
    }
    if matches!(action,0|1)&&!matches!(mouse,0|1){action=-1;}
    if clicked==-999&&matches!(action,0|1){if let Some(mut source)=cursor.take(){let mut out=source.clone();out.count=if mouse==1{1}else{source.count};source.count-=out.count;cursor=(source.count>0).then_some(source);drops.push(out);}}
    else if clicked==4{
        if action==0{
            if let Some(out)=result(&v){let room=cursor.as_ref().map_or(max(&out),|c|if c.same_item_same_components(&out){max(c).saturating_sub(c.count)}else{0});
                let n=room.min(if cursor.is_none()&&mouse==1{out.count.div_ceil(2)}else{out.count});
                if let Some(out)=take_result(&mut v,n){if let Some(c)=cursor.as_mut(){c.count+=out.count;}else{cursor=Some(out);}}
            }
        }else if action==1{
            while let Some(out)=result(&v){let before=inv.clone();let rest=fit_inventory(&mut inv,out.clone(),true,&max);let n=out.count-rest.as_ref().map_or(0,|s|s.count);
                if n==0{inv=before;break;}take_result(&mut v,n);}
        }else if action==2&&matches!(mouse,0..=8|40){
            let dest=if mouse==40{&mut offhand}else{&mut inv[mouse as usize]};if dest.is_none(){if let Some(out)=result(&v){*dest=take_result(&mut v,out.count.min(max(&out)));}}
        }else if action==3&&creative&&cursor.is_none(){cursor=result(&v).map(|mut s|{s.count=max(&s);s});}
        else if action==4&&cursor.is_none(){if let Some(out)=take_result(&mut v,if mouse==0{1}else{u32::MAX}){drops.push(out);}}
    }else if (0..4).contains(&clicked)||(9..45).contains(&clicked){
        if action==0{
            let mut ring=get(&v,&inv,clicked);let ring_click=mouse==1&&ring.as_mut().is_some_and(|ring|data::ring_click(ring,&mut cursor));
            if ring_click{set(&mut v,&mut inv,clicked,ring);}
            else if let Some(c)=cursor.as_ref(){if can_put(game,&v,&inv,clicked,c){let n=if mouse==1{1}else{c.count};let input=c.clone();let moved=put(game,&mut v,&mut inv,clicked,&input,n);
                if moved>0{let c=cursor.as_mut().unwrap();c.count-=moved;if c.count==0{cursor=None;}}
                else if get(&v,&inv,clicked).as_ref().is_some_and(|s|!s.same_item_same_components(&input))&&input.count<=max(&input){let old=get(&v,&inv,clicked);set(&mut v,&mut inv,clicked,Some(input));cursor=old;}
            }}else if let Some(mut out)=get(&v,&inv,clicked){let n=if mouse==1{out.count.div_ceil(2)}else{out.count};cursor=take(&mut v,&mut inv,clicked,n);out.count=0;}
        }else if action==1{
            if clicked<4{if let Some(out)=get(&v,&inv,clicked){let rest=fit_inventory(&mut inv,out,true,&max);set(&mut v,&mut inv,clicked,rest);}}
            else{let i=inventory_slot(clicked).unwrap();if let Some(input)=inv[i].clone(){
                let valid=data::framed_id(&input.item).is_some()||material(game,&input);
                let range=if data::framed_id(&input.item).is_some(){0..1}else if material(game,&input){1..4}else{0..0};let mut left=input.count;
                for target in range{let mut source=input.clone();source.count=left;left-=put(game,&mut v,&mut inv,target,&source,left);}
                inv[i]=if left>0{let mut input=input;input.count=left;Some(input)}else{None};
                if !valid&&left>0{let mut stack=inv[i].take().unwrap();let order=if i<9{(9..36).collect::<Vec<_>>()}else{(0..9).collect()};merge_into(&mut inv,&mut stack,&order,&max);inv[i]=(stack.count>0).then_some(stack);}
            }}
        }else if action==2&&matches!(mouse,0..=8|40){
            let source=if mouse==40{offhand.clone()}else{inv[mouse as usize].clone()};let old=get(&v,&inv,clicked);
            if source.as_ref().is_none_or(|s|can_put(game,&v,&inv,clicked,s)){
                set(&mut v,&mut inv,clicked,source);if mouse==40{offhand=old;}else{inv[mouse as usize]=old;}
            }
        }else if action==3&&creative&&cursor.is_none(){cursor=get(&v,&inv,clicked).map(|mut s|{s.count=max(&s);s});}
        else if action==4&&cursor.is_none(){if let Some(out)=take(&mut v,&mut inv,clicked,if mouse==0{1}else{u32::MAX}){drops.push(out);}}
    }
    if action==6&&cursor.is_some()&&((0..5).contains(&clicked)||(9..45).contains(&clicked))&&(if clicked==4{result(&v).is_none()}else{get(&v,&inv,clicked).is_none()}){
        let c=cursor.as_mut().unwrap();let order:Vec<i32>=if mouse==0{(0..45).collect()}else{(0..45).rev().collect()};
        for full in [false,true]{for &s in &order{if c.count>=max(c){break;}if let Some(item)=get(&v,&inv,s){if item.same_item_same_components(c)&&(item.count==max(&item))==full{
            if let Some(out)=take(&mut v,&mut inv,s,max(c)-c.count){c.count+=out.count;}
        }}}}
    }
    if v[0] != initial_target { unpack(&mut v); }
    (v,inv,cursor,offhand,drops)
}
fn supports_front(item:&str)->bool{!item.ends_with("_trim")&&!item.ends_with("controller_io")}
pub(crate) fn result(v:&[Option<ItemStack>])->Option<ItemStack>{
    let target=v[0].as_ref()?;let side=v[1].as_ref()?;let front=if supports_front(&target.item){v[3].as_ref()}else{None};
    let mut out=data::make_frame(target,side,v[2].as_ref(),front)?;
    out.count=[Some(target),Some(side),v[2].as_ref(),front].into_iter().flatten().map(|s|s.count).min()?;
    (out.count>0).then_some(out)
}
pub(crate) fn shown(v:&[Option<ItemStack>])->Vec<Option<ItemStack>>{let mut slots=v.to_vec();slots.push(result(v));slots.resize(9,None);slots}
pub(crate) fn unpack(v:&mut Vec<Option<ItemStack>>){
    let Some(input)=v[0].as_ref()else{return;};let Some((base,materials))=data::unpack_frame(input)else{return;};
    if materials.iter().enumerate().any(|(i,s)|s.is_some()&&v[i+1].is_some()){return;}
    v[0]=Some(base);for (i,material) in materials.into_iter().enumerate(){if material.is_some(){v[i+1]=material;}}
}
fn take_result(v:&mut [Option<ItemStack>],amount:u32)->Option<ItemStack>{
    let mut out=result(v)?;out.count=out.count.min(amount);if out.count==0{return None;}
    for i in 0..4{if i==3&&!supports_front(&out.item){continue;}if let Some(s)=&mut v[i]{s.count-=out.count;if s.count==0{v[i]=None;}}}Some(out)
}
fn inventory_slot(slot:i32)->Option<usize>{crate::menu_context::inventory_slot(9,slot)}
fn get(v:&[Option<ItemStack>],inv:&[Option<ItemStack>],slot:i32)->Option<ItemStack>{if (0..4).contains(&slot){v[slot as usize].clone()}else{inventory_slot(slot).and_then(|i|inv[i].clone())}}
fn set(v:&mut [Option<ItemStack>],inv:&mut [Option<ItemStack>],slot:i32,item:Option<ItemStack>){if (0..4).contains(&slot){v[slot as usize]=item;}else if let Some(i)=inventory_slot(slot){inv[i]=item;}}
fn take(v:&mut [Option<ItemStack>],inv:&mut [Option<ItemStack>],slot:i32,amount:u32)->Option<ItemStack>{
    let mut item=get(v,inv,slot)?;let mut out=item.clone();out.count=amount.min(item.count);item.count-=out.count;set(v,inv,slot,(item.count>0).then_some(item));Some(out)
}
fn can_put(game:&Context<'_>,v:&[Option<ItemStack>],inv:&[Option<ItemStack>],slot:i32,s:&ItemStack)->bool{
    if (0..4).contains(&slot){accepts(game,v,slot as usize,s)}else{inventory_slot(slot).is_some_and(|i|i<inv.len())}
}
fn put(game:&Context<'_>,v:&mut Vec<Option<ItemStack>>,inv:&mut [Option<ItemStack>],slot:i32,input:&ItemStack,amount:u32)->u32{
    if amount==0||!can_put(game,v,inv,slot,input){return 0;}let existing=get(v,inv,slot);
    if existing.as_ref().is_some_and(|s|!s.same_item_same_components(input)){return 0;}
    let count=existing.as_ref().map_or(0,|s|s.count);let put=amount.min(input.count).min(game.stack_max_size(input).saturating_sub(count));
    if put>0{let mut out=input.clone();out.count=count+put;set(v,inv,slot,Some(out));if slot==0{unpack(v);}}put
}
fn merge_into(inv:&mut [Option<ItemStack>],source:&mut ItemStack,order:&[usize],max:&impl Fn(&ItemStack)->u32){
    for &i in order{if let Some(s)=inv[i].as_mut().filter(|s|s.same_item_same_components(source)){let n=source.count.min(max(s).saturating_sub(s.count));s.count+=n;source.count-=n;}}
    for &i in order{if source.count>0&&inv[i].is_none(){let mut out=source.clone();out.count=source.count.min(max(source));source.count-=out.count;inv[i]=Some(out);}}
}
fn fit_inventory(inv:&mut [Option<ItemStack>],mut source:ItemStack,reverse:bool,max:&impl Fn(&ItemStack)->u32)->Option<ItemStack>{
    let order=if reverse{(0..9).rev().chain((9..36).rev()).collect::<Vec<_>>()}else{(0..36).collect()};merge_into(inv,&mut source,&order,max);(source.count>0).then_some(source)
}

