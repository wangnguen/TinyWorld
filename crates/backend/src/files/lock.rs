//! Files in a zip that need a password: the old way, which every program knows and which is easy to break, and AES.

use super::{Outcome, Reason, Secret, Trouble};
use aes::cipher::{BlockCipherEncrypt, KeyInit};
use aes::{Aes128, Aes192, Aes256};
use hmac::{Hmac, Mac};
use pbkdf2::pbkdf2_hmac;
use sha1::Sha1;
use std::io::{self, ErrorKind, Read};

const ROUNDS: u32 = 1000;
/// Follow the salt of AES, and what is locked.
const CHECK: usize = 2;
const SEAL: usize = 10;
const BLOCK: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lock {
    /// The last byte before the file, which tells most wrong passwords.
    Old { check: u8 },
    /// 1 to 3, for keys of 128, 192 and 256 bits. `sums`: the list has the sum of the file too.
    Aes { strength: u8, sums: bool },
}

impl Lock {
    /// Opens a file of `packed` bytes. `Reason::Locked` when `secret` is not the right one.
    pub fn open<'a>(self, mut from: impl Read + 'a, packed: u64, secret: &Secret) -> Outcome<Box<dyn Read + 'a>> {
        let broken = |e: io::Error| Trouble::new(Reason::Read, e);
        match self {
            Self::Old { check } => {
                let mut keys = Keys::new(secret.text().as_bytes());
                let mut head = [0; 12];
                from.read_exact(&mut head).map_err(broken)?;
                keys.open(&mut head);
                if head[11] != check {
                    return Err(Reason::Locked.into());
                }
                Ok(Box::new(Old { from, keys }))
            }
            Self::Aes { strength, .. } => {
                let key = 8 + 8 * usize::from(strength);
                let mut salt = vec![0; key / 2];
                let mut check = [0; CHECK];
                from.read_exact(&mut salt).map_err(broken)?;
                from.read_exact(&mut check).map_err(broken)?;
                let left = packed.checked_sub((salt.len() + CHECK + SEAL) as u64);
                let left = left.ok_or_else(|| Trouble::new(Reason::Read, "too short for its lock"))?;
                let mut made = vec![0; 2 * key + CHECK];
                pbkdf2_hmac::<Sha1>(secret.text().as_bytes(), &salt, ROUNDS, &mut made);
                if made[2 * key..] != check {
                    return Err(Reason::Locked.into());
                }
                let odd = |_| Trouble::new(Reason::Method, format!("strength {strength}"));
                let cipher = match strength {
                    1 => Cipher::Small(Aes128::new_from_slice(&made[..key]).map_err(odd)?),
                    2 => Cipher::Middle(Aes192::new_from_slice(&made[..key]).map_err(odd)?),
                    _ => Cipher::Large(Aes256::new_from_slice(&made[..key]).map_err(odd)?),
                };
                Ok(Box::new(Sealed {
                    from,
                    left,
                    cipher,
                    seal: Hmac::new_from_slice(&made[key..2 * key]).map_err(odd)?,
                    number: 0,
                    block: [0; BLOCK],
                    used: BLOCK,
                }))
            }
        }
    }
}

struct Keys([u32; 3]);

const TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let (mut value, mut bit) = (i as u32, 0);
        while bit < 8 {
            value = (value >> 1) ^ if value & 1 == 1 { 0xedb8_8320 } else { 0 };
            bit += 1;
        }
        table[i] = value;
        i += 1;
    }
    table
};

fn mix(sum: u32, byte: u8) -> u32 {
    (sum >> 8) ^ TABLE[usize::from(sum as u8 ^ byte)]
}

impl Keys {
    fn new(password: &[u8]) -> Self {
        let mut keys = Self([0x1234_5678, 0x2345_6789, 0x3456_7890]);
        password.iter().for_each(|byte| keys.next(*byte));
        keys
    }

    fn next(&mut self, byte: u8) {
        let [a, b, c] = &mut self.0;
        *a = mix(*a, byte);
        *b = b.wrapping_add(*a & 0xff).wrapping_mul(134_775_813).wrapping_add(1);
        *c = mix(*c, (*b >> 24) as u8);
    }

    fn open(&mut self, bytes: &mut [u8]) {
        for byte in bytes {
            let part = (self.0[2] | 2) & 0xffff;
            *byte ^= (part.wrapping_mul(part ^ 1) >> 8) as u8;
            self.next(*byte);
        }
    }
}

struct Old<R> {
    from: R,
    keys: Keys,
}

impl<R: Read> Read for Old<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.from.read(buffer)?;
        self.keys.open(&mut buffer[..count]);
        Ok(count)
    }
}

enum Cipher {
    Small(Aes128),
    Middle(Aes192),
    Large(Aes256),
}

struct Sealed<R> {
    from: R,
    left: u64,
    cipher: Cipher,
    seal: Hmac<Sha1>,
    /// Of the block in use, which is mixed into the file up to `used`.
    number: u128,
    block: [u8; BLOCK],
    used: usize,
}

impl<R: Read> Read for Sealed<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let most = buffer.len().min(usize::try_from(self.left).unwrap_or(usize::MAX));
        if most == 0 {
            return Ok(0);
        }
        let count = self.from.read(&mut buffer[..most])?;
        if count == 0 {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        self.left -= count as u64;
        self.seal.update(&buffer[..count]);
        for byte in &mut buffer[..count] {
            if self.used == BLOCK {
                self.number += 1;
                let mut block = self.number.to_le_bytes().into();
                match &self.cipher {
                    Cipher::Small(cipher) => cipher.encrypt_block(&mut block),
                    Cipher::Middle(cipher) => cipher.encrypt_block(&mut block),
                    Cipher::Large(cipher) => cipher.encrypt_block(&mut block),
                }
                (self.block, self.used) = (block.into(), 0);
            }
            *byte ^= self.block[self.used];
            self.used += 1;
        }
        if self.left == 0 {
            // Looked at before the last piece is handed out: nobody may ask for more after that.
            let mut seal = [0; SEAL];
            self.from.read_exact(&mut seal)?;
            let found = self.seal.clone().verify_truncated_left(&seal);
            found.map_err(|_| io::Error::new(ErrorKind::InvalidData, "the seal is broken"))?;
        }
        Ok(count)
    }
}
