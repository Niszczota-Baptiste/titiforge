//! Le codec des documents du MONDE — composants, éléments typés : des
//! entiers en petit-boutiste, des chaînes et des blobs préfixés de leur
//! longueur.
//!
//! Un seul codec pour tous les documents : deux copies auraient fini par ne
//! pas relire pareil un blob tronqué — et c'est précisément le cas où la
//! lecture doit refuser.

pub(crate) struct W(pub(crate) Vec<u8>);

impl W {
    pub(crate) fn octets(&mut self, b: &[u8]) -> &mut Self {
        self.0.extend_from_slice(b);
        self
    }
    pub(crate) fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    pub(crate) fn u16(&mut self, v: u16) -> &mut Self {
        self.octets(&v.to_le_bytes())
    }
    pub(crate) fn u32(&mut self, v: u32) -> &mut Self {
        self.octets(&v.to_le_bytes())
    }
    pub(crate) fn u64(&mut self, v: u64) -> &mut Self {
        self.octets(&v.to_le_bytes())
    }
    pub(crate) fn i32(&mut self, v: i32) -> &mut Self {
        self.octets(&v.to_le_bytes())
    }
    pub(crate) fn texte(&mut self, s: &str) -> &mut Self {
        self.blob(s.as_bytes())
    }
    pub(crate) fn blob(&mut self, b: &[u8]) -> &mut Self {
        self.u32(b.len() as u32).octets(b)
    }
}

pub(crate) struct R<'a> {
    pub(crate) b: &'a [u8],
    pub(crate) p: usize,
}

impl<'a> R<'a> {
    /// Des octets, ou `None` s'il n'y en a pas assez — vérifié AVANT de
    /// prendre, jamais après.
    pub(crate) fn octets(&mut self, n: usize) -> Option<&'a [u8]> {
        let fin = self.p.checked_add(n)?;
        let s = self.b.get(self.p..fin)?;
        self.p = fin;
        Some(s)
    }
    pub(crate) fn u8(&mut self) -> Option<u8> {
        Some(self.octets(1)?[0])
    }
    pub(crate) fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.octets(2)?.try_into().ok()?))
    }
    pub(crate) fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.octets(4)?.try_into().ok()?))
    }
    pub(crate) fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.octets(8)?.try_into().ok()?))
    }
    pub(crate) fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.octets(4)?.try_into().ok()?))
    }
    pub(crate) fn blob(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()? as usize;
        self.octets(n)
    }
    pub(crate) fn texte(&mut self) -> Option<String> {
        String::from_utf8(self.blob()?.to_vec()).ok()
    }
}
