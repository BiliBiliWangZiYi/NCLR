//! `packets/*`: the Java wire format on the Java channel names, sent as raw plugin channels so
//! a Fabric server running ItemSwapper understands them as well as a Horizon one.

use mod_api::{ClientHost, Host, ItemStack, PayloadBytes, PayloadId};

pub const SWAP: &str = "itemswapper:swap";
pub const REFILL: &str = "itemswapper:refill";
pub const REQUEST_AVAILABILITY: &str = "itemswapper:request_availability";
pub const EMPTY_SLOT: &str = "itemswapper:empty_slot";
pub const SWITCH_ITEM: &str = "itemswapper:switch_item";
pub const REQUEST_ANY_ITEM: &str = "itemswapper:request_any_item";
pub const REQUEST_CONTAINER: &str = "itemswapper:request_container";
pub const EXCHANGE_CONTAINER_SLOT: &str = "itemswapper:exchange_container_slot";

pub const ENABLE_SHULKER: &str = "itemswapper:enableshulker";
pub const ENABLE_REFILL: &str = "itemswapper:enablerefill";
pub const DISABLE: &str = "itemswapper:disable";
pub const ITEM_AVAILABILITY: &str = "itemswapper:item_availability";
pub const CONTAINER_CONTENT: &str = "itemswapper:container_content";

pub const SERVERBOUND: [&str; 8] = [
    SWAP,
    REFILL,
    REQUEST_AVAILABILITY,
    EMPTY_SLOT,
    SWITCH_ITEM,
    REQUEST_ANY_ITEM,
    REQUEST_CONTAINER,
    EXCHANGE_CONTAINER_SLOT,
];
pub const CLIENTBOUND: [&str; 5] = [ENABLE_SHULKER, ENABLE_REFILL, DISABLE, ITEM_AVAILABILITY, CONTAINER_CONTENT];

/// `FriendlyByteBuf`, the parts the packets use.
#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn byte(mut self, v: u8) -> Self {
        self.0.push(v);
        self
    }
    pub fn int(mut self, v: i32) -> Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn boolean(self, v: bool) -> Self {
        self.byte(u8::from(v))
    }
    pub fn utf(mut self, v: &str) -> Self {
        let mut n = v.len() as u32;
        loop {
            let low = (n & 0x7f) as u8;
            n >>= 7;
            self.0.push(if n == 0 { low } else { low | 0x80 });
            if n == 0 {
                break;
            }
        }
        self.0.extend_from_slice(v.as_bytes());
        self
    }
}

pub struct Reader<'a>(pub &'a [u8]);

impl Reader<'_> {
    pub fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*first)
    }
    pub fn int(&mut self) -> Option<i32> {
        let (bytes, rest) = self.0.split_first_chunk::<4>()?;
        self.0 = rest;
        Some(i32::from_be_bytes(*bytes))
    }
    pub fn boolean(&mut self) -> Option<bool> {
        self.byte().map(|b| b != 0)
    }
    pub fn utf(&mut self) -> Option<String> {
        let mut length = 0usize;
        for shift in 0..5 {
            let b = self.byte()?;
            length |= usize::from(b & 0x7f) << (shift * 7);
            if b & 0x80 == 0 {
                break;
            }
        }
        if length > self.0.len() {
            return None;
        }
        let (text, rest) = self.0.split_at(length);
        self.0 = rest;
        String::from_utf8(text.to_vec()).ok()
    }
}

/// `RemoteItem`: one stack of a container the server reports; `None` is an empty grid slot.
#[derive(Clone, Debug)]
pub struct RemoteItem {
    pub provider: String,
    pub stack: Option<ItemStack>,
    pub slot: i32,
    pub id: i32,
    pub count: i32,
}

impl RemoteItem {
    pub fn write(&self, host: &dyn Host, w: Writer) -> Writer {
        let encoded = self.stack.as_ref().and_then(|s| host.item_to_snbt(s)).unwrap_or_default();
        w.byte(0).utf(&self.provider).utf(&encoded).int(self.slot).int(self.id).int(self.count)
    }

    pub fn read(host: &dyn Host, r: &mut Reader<'_>) -> Option<Self> {
        if r.byte()? != 0 {
            return None;
        }
        let provider = r.utf()?;
        let encoded = r.utf()?;
        let stack = if encoded.is_empty() { None } else { Some(host.item_from_snbt(&encoded)?) };
        Some(Self { provider, stack, slot: r.int()?, id: r.int()?, count: r.int()? })
    }

    pub fn read_list(host: &dyn Host, r: &mut Reader<'_>) -> Option<Vec<Self>> {
        let size = r.int()?;
        (0..size).map(|_| Self::read(host, r)).collect()
    }

    pub fn write_list(host: &dyn Host, w: Writer, items: &[Self]) -> Writer {
        items.iter().fold(w.int(items.len() as i32), |w, item| item.write(host, w))
    }
}

/// `ItemListing`: item ids.
pub fn listing(w: Writer, items: &[String]) -> Writer {
    items.iter().fold(w.byte(0).int(items.len() as i32), |w, item| w.utf(item))
}

pub fn read_listing(r: &mut Reader<'_>) -> Option<Vec<String>> {
    if r.byte()? != 0 {
        return None;
    }
    let size = r.int()?;
    if size > 1000 {
        return None;
    }
    (0..size).map(|_| r.utf()).collect()
}

/// `ClientNetworkUtil.sendPacket`. A server without the mod ignores the channel.
pub fn send(host: &dyn ClientHost, channel: &str, w: Writer) {
    if let Err(e) = host.queue_payload_to_server(&PayloadId(channel.to_owned()), PayloadBytes(w.0)) {
        log::debug!("{channel} not sent: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wire_is_friendly_byte_bufs() {
        let w = listing(Writer::default().int(3), &["minecraft:stone".to_owned()]);
        assert_eq!(&w.0[..9], &[0, 0, 0, 3, 0, 0, 0, 0, 1]);
        assert_eq!(w.0[9], 15);
        let mut r = Reader(&w.0);
        assert_eq!(r.int(), Some(3));
        assert_eq!(read_listing(&mut r), Some(vec!["minecraft:stone".to_owned()]));
        assert!(r.0.is_empty());
    }
}
