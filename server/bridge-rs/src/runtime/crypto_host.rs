// 原生密码学与压缩编解码内核：为 .codaplugin、.qplug 与洛雪脚本提供零外部依赖的高性能加解密。

use aes::{Aes128, Aes192, Aes256};
use aes_gcm::{aead::{Aead, KeyInit as GcmKeyInit, Payload}, Aes128Gcm, Aes256Gcm, Nonce};
use base64::{engine::general_purpose::{STANDARD as B64_STD, URL_SAFE_NO_PAD as B64_URL}, Engine};
use cipher::block_padding::{NoPadding, Pkcs7};
use cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit, StreamCipher};
use des::{Des, TdesEde3};
use flate2::read::{DeflateDecoder, GzDecoder, ZlibDecoder};
use flate2::write::{DeflateEncoder, GzEncoder, ZlibEncoder};
use flate2::Compression;
use hmac::{Hmac, KeyInit as HmacKeyInit, Mac};
use md5::Md5;
use num_bigint::BigUint;
use rand::RngCore;
use rsa::pkcs1::DecodeRsaPublicKey;
use rsa::pkcs8::DecodePublicKey;
use rsa::PublicKey as RsaPublicKey;
use serde_json::{json, Value};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use std::io::{Read, Write};
use x25519_dalek::{PublicKey, StaticSecret};

type HmacMd5 = Hmac<Md5>;
type HmacSha1 = Hmac<Sha1>;
type HmacSha256 = Hmac<Sha256>;
type HmacSha512 = Hmac<Sha512>;

pub fn decode_input(val: &Value, encoding: Option<&str>) -> Result<Vec<u8>, String> {
    if let Some(s) = val.as_str() {
        return match encoding.unwrap_or("utf8").to_ascii_lowercase().as_str() {
            "base64" | "b64" => decode_b64_flexible(s),
            "hex" => hex::decode(s.replace([' ', '\n', '\r', '\t'], ""))
                .map_err(|e| format!("hex 解码失败: {e}")),
            "latin1" => Ok(s.chars().map(|c| (c as u32 & 0xff) as u8).collect()),
            _ => Ok(s.as_bytes().to_vec()),
        };
    }
    if let Some(obj) = val.as_object() {
        if let Some(b64) = obj.get("base64").and_then(|v| v.as_str()) {
            return decode_b64_flexible(b64);
        }
        if let Some(h) = obj.get("hex").and_then(|v| v.as_str()) {
            return hex::decode(h.replace([' ', '\n', '\r', '\t'], ""))
                .map_err(|e| format!("hex 解码失败: {e}"));
        }
    }
    if let Some(arr) = val.as_array() {
        return Ok(arr
            .iter()
            .filter_map(|n| n.as_u64().map(|x| (x & 0xff) as u8))
            .collect());
    }
    Ok(Vec::new())
}

pub fn decode_b64_flexible(raw: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            other => other,
        })
        .collect();
    let pad = (4 - (cleaned.len() % 4)) % 4;
    let padded = format!("{cleaned}{}", "=".repeat(pad));
    B64_STD
        .decode(padded.as_bytes())
        .map_err(|e| format!("base64 解码失败: {e}"))
}

pub fn encode_output(bytes: &[u8], encoding: &str) -> Value {
    match encoding.to_ascii_lowercase().as_str() {
        "hex" => Value::String(hex::encode(bytes)),
        "base64" => Value::String(B64_STD.encode(bytes)),
        "base64url" => Value::String(B64_URL.encode(bytes)),
        "utf8" => Value::String(String::from_utf8_lossy(bytes).into_owned()),
        _ => json!({ "base64": B64_STD.encode(bytes) }),
    }
}

pub fn hash_bytes(alg: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    match alg.to_ascii_lowercase().replace('-', "").as_str() {
        "md5" => Ok(Md5::digest(data).to_vec()),
        "sha1" => Ok(Sha1::digest(data).to_vec()),
        "sha256" => Ok(Sha256::digest(data).to_vec()),
        "sha512" => Ok(Sha512::digest(data).to_vec()),
        other => Err(format!("不支持的哈希算法: {other}")),
    }
}

pub fn hmac_bytes(alg: &str, key: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    match alg.to_ascii_lowercase().replace('-', "").as_str() {
        "md5" | "hmacmd5" => {
            let mut m = <HmacMd5 as HmacKeyInit>::new_from_slice(key).map_err(|e| e.to_string())?;
            m.update(data);
            Ok(m.finalize().into_bytes().to_vec())
        }
        "sha1" | "hmacsha1" => {
            let mut m = <HmacSha1 as HmacKeyInit>::new_from_slice(key).map_err(|e| e.to_string())?;
            m.update(data);
            Ok(m.finalize().into_bytes().to_vec())
        }
        "sha256" | "hmacsha256" => {
            let mut m = <HmacSha256 as HmacKeyInit>::new_from_slice(key).map_err(|e| e.to_string())?;
            m.update(data);
            Ok(m.finalize().into_bytes().to_vec())
        }
        "sha512" | "hmacsha512" => {
            let mut m = <HmacSha512 as HmacKeyInit>::new_from_slice(key).map_err(|e| e.to_string())?;
            m.update(data);
            Ok(m.finalize().into_bytes().to_vec())
        }
        other => Err(format!("不支持的 HMAC 算法: {other}")),
    }
}

pub fn symmetric_cipher(
    family: &str,
    encrypt: bool,
    mode: &str,
    padded: bool,
    key: &[u8],
    iv: Option<&[u8]>,
    aad: Option<&[u8]>,
    tag: Option<&[u8]>,
    data: &[u8],
) -> Result<Vec<u8>, String> {
    let mode_lc = mode.to_ascii_lowercase();
    match family {
        "aes" => run_aes(encrypt, &mode_lc, padded, key, iv, aad, tag, data),
        "des" => run_des(encrypt, &mode_lc, padded, key, iv, data),
        "3des" | "tripledes" | "des-ede3" => run_3des(encrypt, &mode_lc, padded, key, iv, data),
        other => Err(format!("不支持的对称算法族: {other}")),
    }
}

macro_rules! run_cbc_ecb {
    ($cipher:ty, $encrypt:expr, $mode:expr, $padded:expr, $key:expr, $iv:expr, $bs:expr, $data:expr) => {{
        match ($mode, $encrypt, $padded) {
            ("cbc", true, true) => {
                let iv_bytes = $iv.unwrap_or(&[0u8; $bs]);
                let c = cbc::Encryptor::<$cipher>::new_from_slices($key, iv_bytes)
                    .map_err(|e| format!("CBC 初始化失败: {e}"))?;
                Ok(c.encrypt_padded_vec_mut::<Pkcs7>($data))
            }
            ("cbc", true, false) => {
                let iv_bytes = $iv.unwrap_or(&[0u8; $bs]);
                let mut buf = $data.to_vec();
                let len = buf.len();
                let c = cbc::Encryptor::<$cipher>::new_from_slices($key, iv_bytes)
                    .map_err(|e| format!("CBC 初始化失败: {e}"))?;
                let out = c
                    .encrypt_padded_mut::<NoPadding>(&mut buf, len)
                    .map_err(|e| format!("CBC 无填充加密失败: {e}"))?;
                Ok(out.to_vec())
            }
            ("cbc", false, true) => {
                let iv_bytes = $iv.unwrap_or(&[0u8; $bs]);
                let d = cbc::Decryptor::<$cipher>::new_from_slices($key, iv_bytes)
                    .map_err(|e| format!("CBC 解密初始化失败: {e}"))?;
                d.decrypt_padded_vec_mut::<Pkcs7>($data)
                    .map_err(|e| format!("CBC PKCS7 解密失败: {e}"))
            }
            ("cbc", false, false) => {
                let iv_bytes = $iv.unwrap_or(&[0u8; $bs]);
                let d = cbc::Decryptor::<$cipher>::new_from_slices($key, iv_bytes)
                    .map_err(|e| format!("CBC 解密初始化失败: {e}"))?;
                d.decrypt_padded_vec_mut::<NoPadding>($data)
                    .map_err(|e| format!("CBC 无填充解密失败: {e}"))
            }
            ("ecb", true, true) => {
                let c = ecb::Encryptor::<$cipher>::new_from_slice($key)
                    .map_err(|e| format!("ECB 初始化失败: {e}"))?;
                Ok(c.encrypt_padded_vec_mut::<Pkcs7>($data))
            }
            ("ecb", true, false) => {
                let mut buf = $data.to_vec();
                let len = buf.len();
                let c = ecb::Encryptor::<$cipher>::new_from_slice($key)
                    .map_err(|e| format!("ECB 初始化失败: {e}"))?;
                let out = c
                    .encrypt_padded_mut::<NoPadding>(&mut buf, len)
                    .map_err(|e| format!("ECB 无填充加密失败: {e}"))?;
                Ok(out.to_vec())
            }
            ("ecb", false, true) => {
                let d = ecb::Decryptor::<$cipher>::new_from_slice($key)
                    .map_err(|e| format!("ECB 解密初始化失败: {e}"))?;
                d.decrypt_padded_vec_mut::<Pkcs7>($data)
                    .map_err(|e| format!("ECB PKCS7 解密失败: {e}"))
            }
            ("ecb", false, false) => {
                let d = ecb::Decryptor::<$cipher>::new_from_slice($key)
                    .map_err(|e| format!("ECB 解密初始化失败: {e}"))?;
                d.decrypt_padded_vec_mut::<NoPadding>($data)
                    .map_err(|e| format!("ECB 无填充解密失败: {e}"))
            }
            _ => Err(format!("不支持的分组模式: {}", $mode)),
        }
    }};
}

fn run_aes(
    encrypt: bool,
    mode: &str,
    padded: bool,
    key: &[u8],
    iv: Option<&[u8]>,
    aad: Option<&[u8]>,
    tag: Option<&[u8]>,
    data: &[u8],
) -> Result<Vec<u8>, String> {
    if mode == "ctr" {
        let iv_bytes = iv.unwrap_or(&[0u8; 16]);
        let mut buf = data.to_vec();
        match key.len() {
            16 => {
                let mut c = ctr::Ctr128BE::<Aes128>::new_from_slices(key, iv_bytes)
                    .map_err(|e| format!("AES-128-CTR 初始化失败: {e}"))?;
                c.apply_keystream(&mut buf);
            }
            24 => {
                let mut c = ctr::Ctr128BE::<Aes192>::new_from_slices(key, iv_bytes)
                    .map_err(|e| format!("AES-192-CTR 初始化失败: {e}"))?;
                c.apply_keystream(&mut buf);
            }
            32 => {
                let mut c = ctr::Ctr128BE::<Aes256>::new_from_slices(key, iv_bytes)
                    .map_err(|e| format!("AES-256-CTR 初始化失败: {e}"))?;
                c.apply_keystream(&mut buf);
            }
            n => return Err(format!("不支持的 AES 密钥长度: {} bits", n * 8)),
        }
        return Ok(buf);
    }

    if mode == "gcm" {
        let iv_bytes = iv.ok_or_else(|| "AES-GCM 必须提供 12 字节 IV".to_string())?;
        if iv_bytes.len() != 12 {
            return Err("AES-GCM IV 长度必须为 12 字节".to_string());
        }
        let nonce = Nonce::from_slice(iv_bytes);
        let aad_bytes = aad.unwrap_or(&[]);
        let combined = if !encrypt {
            if let Some(t) = tag {
                let mut v = Vec::with_capacity(data.len() + t.len());
                v.extend_from_slice(data);
                v.extend_from_slice(t);
                v
            } else {
                data.to_vec()
            }
        } else {
            data.to_vec()
        };
        let payload = Payload {
            msg: &combined,
            aad: aad_bytes,
        };
        return match (key.len(), encrypt) {
            (16, true) => Aes128Gcm::new_from_slice(key)
                .map_err(|e| e.to_string())?
                .encrypt(nonce, payload)
                .map_err(|_| "AES-128-GCM 加密失败".to_string()),
            (16, false) => Aes128Gcm::new_from_slice(key)
                .map_err(|e| e.to_string())?
                .decrypt(nonce, payload)
                .map_err(|_| "AES-128-GCM 解密失败".to_string()),
            (32, true) => Aes256Gcm::new_from_slice(key)
                .map_err(|e| e.to_string())?
                .encrypt(nonce, payload)
                .map_err(|_| "AES-256-GCM 加密失败".to_string()),
            (32, false) => Aes256Gcm::new_from_slice(key)
                .map_err(|e| e.to_string())?
                .decrypt(nonce, payload)
                .map_err(|_| "AES-256-GCM 解密失败".to_string()),
            (n, _) => Err(format!("AES-GCM 仅支持 128/256 位密钥，收到 {} 位", n * 8)),
        };
    }

    match key.len() {
        16 => run_cbc_ecb!(Aes128, encrypt, mode, padded, key, iv, 16, data),
        24 => run_cbc_ecb!(Aes192, encrypt, mode, padded, key, iv, 16, data),
        32 => run_cbc_ecb!(Aes256, encrypt, mode, padded, key, iv, 16, data),
        n => Err(format!("不支持的 AES 密钥长度: {} bits", n * 8)),
    }
}

fn run_des(
    encrypt: bool,
    mode: &str,
    padded: bool,
    key: &[u8],
    iv: Option<&[u8]>,
    data: &[u8],
) -> Result<Vec<u8>, String> {
    run_cbc_ecb!(Des, encrypt, mode, padded, key, iv, 8, data)
}

fn run_3des(
    encrypt: bool,
    mode: &str,
    padded: bool,
    key: &[u8],
    iv: Option<&[u8]>,
    data: &[u8],
) -> Result<Vec<u8>, String> {
    run_cbc_ecb!(TdesEde3, encrypt, mode, padded, key, iv, 8, data)
}

pub fn mod_pow_hex(
    base_hex: &str,
    exp_hex: &str,
    mod_hex: &str,
    width: Option<usize>,
) -> Result<String, String> {
    let parse_hex = |s: &str| {
        let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        BigUint::parse_bytes(clean.as_bytes(), 16)
            .ok_or_else(|| format!("无效的十六进制大整数: {s}"))
    };
    let b = parse_hex(base_hex)?;
    let e = parse_hex(exp_hex)?;
    let m = parse_hex(mod_hex)?;
    if m <= BigUint::from(1u32) {
        return Err("modPow 模数必须大于 1".to_string());
    }
    let out = b.modpow(&e, &m).to_str_radix(16);
    if let Some(w) = width.filter(|&w| w > out.len() && w <= 32_768) {
        Ok(format!("{}{out}", "0".repeat(w - out.len())))
    } else {
        Ok(out)
    }
}

pub fn rsa_encrypt(data: &[u8], public_key: &str, padding: &str) -> Result<Vec<u8>, String> {
    let pad = padding.trim().to_ascii_lowercase();
    if matches!(pad.as_str(), "none" | "nopadding") && !public_key.contains("BEGIN") {
        let mod_clean: String = public_key.chars().filter(|c| !c.is_whitespace()).collect();
        let data_hex = if data.is_empty() {
            "00".to_string()
        } else {
            hex::encode(data)
        };
        let out_hex = mod_pow_hex(&data_hex, "10001", &mod_clean, Some(mod_clean.len()))?;
        let even_hex = if out_hex.len() % 2 == 1 {
            format!("0{out_hex}")
        } else {
            out_hex
        };
        return hex::decode(even_hex).map_err(|e| format!("RSA 裸模数结果解码失败: {e}"));
    }

    let key = if public_key.contains("BEGIN RSA PUBLIC KEY") {
        RsaPublicKey::from_pkcs1_pem(public_key)
            .map_err(|e| format!("解析 RSA PKCS#1 公钥 PEM 失败: {e}"))?
    } else {
        RsaPublicKey::from_public_key_pem(public_key)
            .map_err(|e| format!("解析 RSA 公钥 PEM 失败: {e}"))?
    };
    match pad.as_str() {
        "oaep" | "oaep-sha1" | "oaep_sha1" => key
            .oaep_encrypt::<Sha1>(data)
            .map_err(|e| format!("RSA-OAEP-SHA1 加密失败: {e}")),
        "oaep-sha256" | "oaep_sha256" | "oaep256" => key
            .oaep_encrypt::<Sha256>(data)
            .map_err(|e| format!("RSA-OAEP-SHA256 加密失败: {e}")),
        "pkcs1" | "pkcs1v15" | "" => key
            .pkcs1v15_encrypt(data)
            .map_err(|e| format!("RSA-PKCS1 加密失败: {e}")),
        other => Err(format!("不支持的 RSA 填充模式: {other}")),
    }
}

pub fn x25519_shared(scalar: &[u8], point: Option<&[u8]>) -> Result<Vec<u8>, String> {
    if scalar.len() != 32 {
        return Err("x25519 scalar 必须为 32 字节".to_string());
    }
    let mut sk_arr = [0u8; 32];
    sk_arr.copy_from_slice(scalar);
    let secret = StaticSecret::from(sk_arr);
    if let Some(pt) = point {
        if pt.len() != 32 {
            return Err("x25519 point 必须为 32 字节".to_string());
        }
        let mut pt_arr = [0u8; 32];
        pt_arr.copy_from_slice(pt);
        let shared = secret.diffie_hellman(&PublicKey::from(pt_arr));
        Ok(shared.as_bytes().to_vec())
    } else {
        let pub_key = PublicKey::from(&secret);
        Ok(pub_key.as_bytes().to_vec())
    }
}

pub fn random_bytes(len: usize) -> Vec<u8> {
    let clamped = len.min(65_536);
    let mut out = vec![0u8; clamped];
    rand::thread_rng().fill_bytes(&mut out);
    out
}

pub fn decompress_bytes(data: &[u8], format: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    match format {
        "gzip" => {
            GzDecoder::new(data)
                .take(16 * 1024 * 1024)
                .read_to_end(&mut out)
                .map_err(|e| format!("gzip 解压失败: {e}"))?;
        }
        "raw" => {
            DeflateDecoder::new(data)
                .take(16 * 1024 * 1024)
                .read_to_end(&mut out)
                .map_err(|e| format!("raw inflate 解压失败: {e}"))?;
        }
        "zlib" => {
            ZlibDecoder::new(data)
                .take(16 * 1024 * 1024)
                .read_to_end(&mut out)
                .map_err(|e| format!("zlib 解压失败: {e}"))?;
        }
        _ => {
            if GzDecoder::new(data).take(16 * 1024 * 1024).read_to_end(&mut out).is_ok()
                && !out.is_empty()
            {
                return Ok(out);
            }
            out.clear();
            if ZlibDecoder::new(data).take(16 * 1024 * 1024).read_to_end(&mut out).is_ok()
                && !out.is_empty()
            {
                return Ok(out);
            }
            out.clear();
            DeflateDecoder::new(data)
                .take(16 * 1024 * 1024)
                .read_to_end(&mut out)
                .map_err(|e| format!("自动解压失败: {e}"))?;
        }
    }
    Ok(out)
}

pub fn compress_bytes(data: &[u8], format: &str) -> Result<Vec<u8>, String> {
    match format {
        "gzip" => {
            let mut enc = GzEncoder::new(Vec::new(), Compression::default());
            enc.write_all(data).map_err(|e| e.to_string())?;
            enc.finish().map_err(|e| e.to_string())
        }
        "raw" => {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(data).map_err(|e| e.to_string())?;
            enc.finish().map_err(|e| e.to_string())
        }
        _ => {
            let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
            enc.write_all(data).map_err(|e| e.to_string())?;
            enc.finish().map_err(|e| e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_RSA_PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\n\
MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAtsQsUV8QpqrygsY+2+JC\n\
Q6Fw8/omM71IM2N/R8pPbzbgOl0p78MZGsgPOQ2HSznjD0FPzsH8oO2B5Uftws04\n\
LHb2HJAYlz25+lN5cqfHAfa3fgmC38FfwBkn7l582UtPWZ/wcBOnyCgb3yLcvJrX\n\
yrt8QxHJgvWO23ITrUVYszImbXQ67YGS0YhMrbixRzmo2tpm3JcIBtnHrEUMsT0N\n\
fFdfsZhTT8YbxBvA8FdODgEwx7u/vf3J9qbi4+Kv8cvqyJuleIRSjVXPsIMnoejI\n\
n04APPKIjpMyQdnWlby7rNyQtE4+CV+jcFjqJbE/Xilcvqxt6DirjFCvYeKYl1uH\n\
LwIDAQAB\n\
-----END PUBLIC KEY-----";

    #[test]
    fn test_hash_and_hmac_algorithms() {
        // FIPS 180-4 标准向量 SHA-256("abc")
        assert_eq!(
            hex::encode(hash_bytes("sha256", b"abc").unwrap()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(hash_bytes("md5", b"abc").unwrap().len(), 16);
        assert_eq!(hash_bytes("sha1", b"abc").unwrap().len(), 20);
        assert_eq!(hash_bytes("sha512", b"abc").unwrap().len(), 64);

        // RFC 4231 Test Case 2 (HMAC-SHA256)
        let mac = hmac_bytes("sha256", b"Jefe", b"what do ya want for nothing?").unwrap();
        assert_eq!(
            hex::encode(mac),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        assert_eq!(hmac_bytes("md5", b"key", b"msg").unwrap().len(), 16);
        assert_eq!(hmac_bytes("sha1", b"key", b"msg").unwrap().len(), 20);
        assert_eq!(hmac_bytes("sha512", b"key", b"msg").unwrap().len(), 64);
    }

    #[test]
    fn test_rsa_encrypt_padding_schemes() {
        let msg = b"coda-omni-rsa-check";
        for pad in ["oaep", "oaep-sha256", "pkcs1"] {
            let cipher = rsa_encrypt(msg, TEST_RSA_PUB_PEM, pad).expect("RSA 加密应成功");
            assert_eq!(cipher.len(), 256);
            assert_ne!(cipher.as_slice(), msg);
        }
    }
}
