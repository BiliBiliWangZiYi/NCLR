use crate::menu_context::*;
use crate::engine as sd;
use crate::compat::Stack as ItemStack;
fn may_take_upgrade(u:sd::Upgrade,creative:bool)->bool{creative||!matches!(u,sd::Upgrade::CreativeStorage|sd::Upgrade::CreativeVending)}
fn upgrade_cursor(g:&mut sd::Group,positions:&mut Vec<usize>,upgrades:&mut Vec<ItemStack>,physical:usize,carried:&mut Option<ItemStack>,access:sd::Access,creative:bool){
    let index=positions.iter().position(|&p|p==physical);
    if let Some(index)=index{if !may_take_upgrade(g.upgrades[index],creative)||g.clone().remove_upgrade(index,access).is_err(){return;}}
    if let Some(input)=carried.as_ref(){
        let Some(u)=upgrade(&input.item)else{return;};
        if !g.can_place_upgrade(index,u,input.count,creative,access){return;}
        if input.count==0||index.is_some_and(|i|upgrades[i].same_item_same_components(input))||index.is_some()&&input.count!=1{return;}
        if index.is_some_and(|i|u.multiplier().is_none()||g.upgrades[i].multiplier().is_none()&&g.upgrades[i]!=sd::Upgrade::OneStack){return;}
        let mut changed=g.clone();let mut mapped=positions.clone();
        let mut changed_items=upgrades.clone();
        let old=index.map(|i|{mapped.remove(i);changed.upgrades.remove(i);changed_items.remove(i)});
        // SlotUpgrade.mayPickup and mayPlace must both allow the exchange.
        if changed.add_upgrade(u,access).is_err(){return;}
        mapped.push(physical);let mut installed=input.clone();installed.count=1;changed_items.push(installed);
        if let Some(old)=old{*carried=Some(old);}
        else{let s=carried.as_mut().unwrap();s.count-=1;if s.count==0{*carried=None;}}
        *g=changed;*positions=mapped;*upgrades=changed_items;
    }else if let Some(index)=index{if g.remove_upgrade(index,access).is_ok(){positions.remove(index);*carried=Some(upgrades.remove(index));}}
}
fn move_inventory(inv:&mut [Option<ItemStack>],index:usize,max:&impl Fn(&ItemStack)->u32){
    let Some(mut input)=inv[index].take()else{return;};
    let range=if index<9{9..36}else{0..9};
    for i in range.clone(){if let Some(s)=inv[i].as_mut().filter(|s|s.same_item_same_components(&input)){
        let n=max(s).saturating_sub(s.count).min(input.count);s.count+=n;input.count-=n;
    }}
    for i in range{if input.count>0&&inv[i].is_none(){let n=max(&input).min(input.count);let mut out=input.clone();out.count=n;inv[i]=Some(out);input.count-=n;}}
    inv[index]=(input.count>0).then_some(input);
}
#[derive(Clone,PartialEq)]
pub(crate) struct DrawerMenu{
    pub(crate) g:sd::Group,pub(crate) positions:Vec<usize>,pub(crate) upgrades:Vec<ItemStack>,
    pub(crate) inv:Vec<Option<ItemStack>>,pub(crate) offhand:Option<ItemStack>,pub(crate) carried:Option<ItemStack>,
}
impl DrawerMenu{
    pub(crate) fn storage_slots(&self, block: &str) -> std::ops::Range<i32> {
        let count = if block.contains("compacting") && self.g.compact.is_none() {
            slots(block)
        } else {
            self.g.drawers.len()
        };
        9..9 + count as i32
    }
    pub(crate) fn visible(&self,block:&str,slot:i32)->bool{(0..7).contains(&slot)||self.storage_slots(block).contains(&slot)||(18..54).contains(&slot)}
    pub(crate) fn stack(&self,game:&Context<'_>,slot:i32)->Option<ItemStack>{
        if (0..7).contains(&slot){return self.positions.iter().position(|&p|p==slot as usize).map(|i|self.upgrades[i].clone());}
        if let Some(i)=inventory_slot(18,slot){return self.inv[i].clone();}
        if (9..9+self.g.drawers.len()as i32).contains(&slot){return self.g.item((slot-9)as usize).and_then(|i|stack(game,i,1));}
        None
    }
    pub(crate) fn may_pickup(&self,slot:i32,access:sd::Access,creative:bool)->bool{
        if (0..7).contains(&slot){return self.positions.iter().position(|&p|p==slot as usize).is_none_or(|i|
            may_take_upgrade(self.g.upgrades[i],creative)&&self.g.clone().remove_upgrade(i,access).is_ok());}
        (18..54).contains(&slot)
    }
    pub(crate) fn take(&mut self,slot:i32,amount:u32,access:sd::Access,creative:bool)->Option<ItemStack>{
        if amount==0||!self.may_pickup(slot,access,creative){return None;}
        if (0..7).contains(&slot){
            let i=self.positions.iter().position(|&p|p==slot as usize)?;
            self.g.remove_upgrade(i,access).ok()?;self.positions.remove(i);return Some(self.upgrades.remove(i));
        }
        let i=inventory_slot(18,slot)?;
        let item=self.inv[i].as_mut()?;let mut out=item.clone();out.count=amount.min(item.count);item.count-=out.count;
        if item.count==0{self.inv[i]=None;}Some(out)
    }
    pub(crate) fn deposit(&mut self,game:&Context<'_>,block:&str,slot:i32,input:&ItemStack,amount:u32,access:sd::Access)->u32{
        if !self.storage_slots(block).contains(&slot)||amount==0{return 0;}
        let clicked = (slot - 9) as usize;
        if self.g.attributes.locked && self.g.item(clicked).is_none() { return 0; }
        let mut g=self.g.clone();if !seed(game,block,&mut g,input,access){return 0;}let key=group_key(game,&g,input);
        // An unseeded compacting drawer may initialize from any cell. Once
        // seeded, each visible cell addresses its own tier.
        let target = if self.g.compact.is_none() && let Some(compact) = &g.compact {
            let Some(tier) = compact.views.iter().position(|(item, _)| item.same_item(&key)) else { return 0; };
            tier
        } else {
            clicked
        };
        let count = u64::from(amount.min(input.count)).min(g.remaining_capacity(target, &key));
        if count == 0 { return 0; }
        let accepted=insert_group(game,&mut g,target,&sd::Stack{item:key,count},access,false).map_or(0,|p|p.stored as u32);
        if accepted>0{self.g=g;}accepted
    }
    pub(crate) fn pickup(&mut self,game:&Context<'_>,block:&str,slot:i32,button:i32,access:sd::Access,creative:bool){
        let max=|s:&ItemStack|game.stack_max_size(s);
        if (0..7).contains(&slot){
            // A full one-item slot cannot merge. When mayPlace refuses a stack
            // of the same upgrade, vanilla tops up the cursor from the slot.
            if let (Some(item),Some(cursor))=(self.stack(game,slot),self.carried.as_ref()){
                if item.same_item_same_components(cursor){
                    // A single storage upgrade passes mayPlace but the slot is
                    // already full. A larger stack, or a non-storage upgrade,
                    // is refused by mayPlace and may take the installed item.
                    let refused=cursor.count>1||upgrade(&item.item).is_none_or(|u|u.multiplier().is_none());
                    if refused&&cursor.count<max(cursor){if let Some(taken)=self.take(slot,1,access,creative){self.carried.as_mut().unwrap().count+=taken.count;}}
                    return;
                }
            }
            upgrade_cursor(&mut self.g,&mut self.positions,&mut self.upgrades,slot as usize,&mut self.carried,access,creative);
        }else if let Some(i)=inventory_slot(18,slot){cursor_click(&mut self.inv[i],&mut self.carried,button==1,&max);}
        else if let Some(mut input)=self.carried.clone(){
            let amount=if button==1{1}else{input.count};input.count-=self.deposit(game,block,slot,&input,amount,access);
            self.carried=(input.count>0).then_some(input);
        }
    }
    pub(crate) fn quick_move(&mut self,game:&Context<'_>,slot:i32,access:sd::Access,creative:bool){
        let max=|s:&ItemStack|game.stack_max_size(s);
        if (0..7).contains(&slot){
            let mut changed=self.clone();let Some(input)=changed.take(slot,1,access,creative)else{return;};
            // Java scans the player slots backwards: hotbar 8..0, main 35..9.
            let order:Vec<usize>=(0..9).rev().chain((9..36).rev()).collect();
            if put_inventory(&mut changed.inv,input,&order,&max).is_none(){*self=changed;}
        }else if let Some(i)=inventory_slot(18,slot){
            if let Some(input)=self.inv[i].clone(){if let (Some(u),Some(free))=(upgrade(&input.item),(0..sd::UPGRADE_SLOTS).find(|p|!self.positions.contains(p))){
                if self.g.add_upgrade(u,access).is_ok(){self.positions.push(free);let mut installed=input;installed.count=1;self.upgrades.push(installed);
                    let s=self.inv[i].as_mut().unwrap();s.count-=1;if s.count==0{self.inv[i]=None;}return;}
            }}
            move_inventory(&mut self.inv,i,&max);
        }
    }
    pub(crate) fn swap(&mut self,game:&Context<'_>,block:&str,slot:i32,button:i32,access:sd::Access,creative:bool){
        if !matches!(button,0..=8|40)||!self.visible(block,slot){return;}
        let mut source=if button==40{self.offhand.clone()}else{self.inv[button as usize].clone()};
        if (0..7).contains(&slot){
            // InventoryUpgrade.canSwapUpgrade checks the original source count.
            if self.stack(game,slot).is_some()&&source.as_ref().is_some_and(|s|s.count>1){return;}
            upgrade_cursor(&mut self.g,&mut self.positions,&mut self.upgrades,slot as usize,&mut source,access,creative);
        }else if let Some(i)=inventory_slot(18,slot){
            if button!=40&&i==button as usize{return;}
            std::mem::swap(&mut self.inv[i],&mut source);
        }else{
            // Stock slots never give their displayed prototype to a swap.
            if self.stack(game,slot).is_some(){return;}
            if let Some(input)=source.as_mut(){input.count-=self.deposit(game,block,slot,input,input.count,access);if input.count==0{source=None;}}
        }
        if button==40{self.offhand=source;}else{self.inv[button as usize]=source;}
    }
    pub(crate) fn drag_accepts(&self,game:&Context<'_>,block:&str,slot:i32,input:&ItemStack,access:sd::Access)->bool{
        if !self.visible(block,slot){return false;}
        if let Some(existing)=self.stack(game,slot){if !existing.same_item_same_components(input)||existing.count>game.stack_max_size(input){return false;}}
        if (0..7).contains(&slot){return self.stack(game,slot).is_none()&&upgrade(&input.item).is_some_and(|u|self.g.clone().add_upgrade(u,access).is_ok());}
        if (18..54).contains(&slot){return true;}
        self.clone().deposit(game,block,slot,input,1,access)>0
    }
    pub(crate) fn drag_put(&mut self,game:&Context<'_>,block:&str,slot:i32,input:&ItemStack,amount:u32,access:sd::Access)->u32{
        if amount==0||!self.drag_accepts(game,block,slot,input,access){return 0;}
        if (0..7).contains(&slot){
            let Some(u)=upgrade(&input.item)else{return 0;};if self.g.add_upgrade(u,access).is_err(){return 0;}
            self.positions.push(slot as usize);let mut installed=input.clone();installed.count=1;self.upgrades.push(installed);return 1;
        }
        if let Some(i)=inventory_slot(18,slot){
            let have=self.inv[i].as_ref().map_or(0,|s|s.count);let put=amount.min(game.stack_max_size(input).saturating_sub(have));
            if put>0{let mut placed=input.clone();placed.count=have+put;self.inv[i]=Some(placed);}return put;
        }
        let mut source=input.clone();source.count=amount;self.deposit(game,block,slot,&source,amount,access)
    }
    pub(crate) fn collect(&mut self,game:&Context<'_>,block:&str,slot:i32,button:i32,access:sd::Access,creative:bool){
        let Some(mut cursor)=self.carried.clone()else{return;};
        if !self.visible(block,slot)||self.stack(game,slot).is_some()&&self.may_pickup(slot,access,creative){return;}
        let max=game.stack_max_size(&cursor);let order:Vec<i32>=if button==0{(0..54).collect()}else{(0..54).rev().collect()};
        for full in [false,true]{for &slot in &order{
            if cursor.count>=max{break;}
            let Some(item)=self.stack(game,slot)else{continue;};
            if !item.same_item_same_components(&cursor)||(item.count==max)!=full{continue;}
            if let Some(taken)=self.take(slot,max-cursor.count,access,creative){cursor.count+=taken.count;}
        }}self.carried=Some(cursor);
    }
}
fn put_inventory(inv:&mut [Option<ItemStack>],mut input:ItemStack,order:&[usize],max:&impl Fn(&ItemStack)->u32)->Option<ItemStack>{
    for &i in order{if let Some(s)=inv[i].as_mut().filter(|s|s.same_item_same_components(&input)){
        let n=max(s).saturating_sub(s.count).min(input.count);s.count+=n;input.count-=n;
    }}
    for &i in order{if input.count>0&&inv[i].is_none(){let mut out=input.clone();out.count=input.count.min(max(&input));input.count-=out.count;inv[i]=Some(out);}}
    (input.count>0).then_some(input)
}
fn cursor_click(slot:&mut Option<ItemStack>,carried:&mut Option<ItemStack>,right:bool,max:&impl Fn(&ItemStack)->u32){
    if right{if let Some(ring)=slot.as_mut(){if crate::items::ring_click(ring,carried){return;}}}
    match (slot.as_mut(),carried.as_mut()){
        (Some(item),None)=>{let n=if right{item.count.div_ceil(2)}else{item.count};let mut out=item.clone();out.count=n;item.count-=n;
            if item.count==0{*slot=None;}*carried=Some(out);}
        (None,Some(item))=>{let n=if right{1}else{item.count.min(max(item))};let mut out=item.clone();out.count=n;item.count-=n;
            if item.count==0{*carried=None;}*slot=Some(out);}
        (Some(a),Some(b)) if a.same_item_same_components(b)=>{let n=max(a).saturating_sub(a.count).min(if right{1}else{b.count});
            a.count+=n;b.count-=n;if b.count==0{*carried=None;}}
        (Some(_),Some(b)) if b.count<=max(b)=>std::mem::swap(slot,carried),_=>{}
    }
}

