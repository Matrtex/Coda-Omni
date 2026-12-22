// Apple 全端插件沙盒原生密码学、编解码、压缩与 URL 解析宿主原语（基于 CommonCrypto/CryptoKit/Security/Compression）。

import CommonCrypto
import CryptoKit
import Foundation
import Security

enum PluginCryptoOps {
    static func decodeHostBytes(_ raw: Any?) -> Data {
        guard let raw, !(raw is NSNull) else { return Data() }
        if let str = raw as? String { return Data(str.utf8) }
        if let dict = raw as? [String: Any] {
            if let b64 = dict["base64"] as? String {
                return decodeBase64Flexible(b64)
            }
            if let hex = dict["hex"] as? String {
                return hexToData(hex)
            }
        }
        return Data("\(raw)".utf8)
    }

    static func decodeBase64Flexible(_ raw: String) -> Data {
        var clean = raw
            .replacingOccurrences(of: "-", with: "+")
            .replacingOccurrences(of: "_", with: "/")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let rem = clean.count % 4
        if rem > 0 { clean += String(repeating: "=", count: 4 - rem) }
        return Data(base64Encoded: clean, options: .ignoreUnknownCharacters) ?? Data()
    }

    static func encodeBase64(_ data: Data, urlSafe: Bool) -> String {
        let std = data.base64EncodedString()
        if !urlSafe { return std }
        return std
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }

    static func formatOutput(_ data: Data, output: String) -> Any {
        switch output.lowercased() {
        case "hex":
            return data.map { String(format: "%02x", $0) }.joined()
        case "base64":
            return data.base64EncodedString()
        case "base64url":
            return encodeBase64(data, urlSafe: true)
        case "utf8":
            return String(data: data, encoding: .utf8) ?? ""
        default:
            return ["base64": data.base64EncodedString()]
        }
    }

    static func hexToData(_ raw: String) -> Data {
        let chars = Array(raw.filter { !$0.isWhitespace })
        var out = Data(capacity: chars.count / 2)
        var i = 0
        while i + 1 < chars.count {
            if let b = UInt8(String([chars[i], chars[i + 1]]), radix: 16) {
                out.append(b)
            }
            i += 2
        }
        return out
    }

    static func handleSyncOp(op: String, payload p: [String: Any]) throws -> Any? {
        switch op {
        case "codec_b64_encode":
            let latin1 = (p["latin1"] as? String) ?? ""
            let bytes = latin1.unicodeScalars.map { UInt8($0.value & 0xFF) }
            return encodeBase64(Data(bytes), urlSafe: (p["url"] as? Bool) ?? false)

        case "codec_b64_bytes":
            let data = decodeHostBytes(p["data"])
            return encodeBase64(data, urlSafe: (p["url"] as? Bool) ?? false)

        case "codec_b64_decode_arr":
            let data = decodeBase64Flexible((p["text"] as? String) ?? "")
            return data.map { Int($0) }

        case "codec_atob":
            let data = decodeBase64Flexible((p["text"] as? String) ?? "")
            return String(data: data, encoding: .isoLatin1) ?? ""

        case "codec_btoa":
            let text = (p["text"] as? String) ?? ""
            let bytes = text.unicodeScalars.map { UInt8($0.value & 0xFF) }
            return Data(bytes).base64EncodedString()

        case "codec_utf8_encode_arr":
            let data = Data(((p["text"] as? String) ?? "").utf8)
            return data.map { Int($0) }

        case "codec_utf8_decode":
            return String(data: decodeHostBytes(p["data"]), encoding: .utf8) ?? ""

        case "codec_hex_encode":
            return decodeHostBytes(p["data"]).map { String(format: "%02x", $0) }.joined()

        case "codec_hex_decode_arr":
            return hexToData((p["text"] as? String) ?? "").map { Int($0) }

        case "codec_inflate":
            let data = decodeHostBytes(p["data"])
            let fmt = ((p["format"] as? String) ?? "auto").lowercased()
            let inflated = try inflateBytes(data, format: fmt)
            return ["base64": inflated.base64EncodedString()]

        case "codec_deflate":
            let data = decodeHostBytes(p["data"])
            let fmt = ((p["format"] as? String) ?? "zlib").lowercased()
            let deflated = try deflateBytes(data, format: fmt)
            return ["base64": deflated.base64EncodedString()]

        case "crypto_hash":
            let alg = ((p["alg"] as? String) ?? "sha256").lowercased()
            let data = decodeHostBytes(p["data"])
            let digest = hashData(alg: alg, data: data)
            return formatOutput(digest, output: (p["output"] as? String) ?? "hex")

        case "crypto_hmac":
            let alg = ((p["alg"] as? String) ?? "sha256").lowercased()
            let key = decodeHostBytes(p["key"])
            let data = decodeHostBytes(p["data"])
            let out = hmacData(alg: alg, key: key, data: data)
            return formatOutput(out, output: (p["output"] as? String) ?? "hex")

        case "crypto_sym":
            return try handleSymmetric(p)

        case "crypto_rsa":
            return try handleRsaEncrypt(p)

        case "crypto_random":
            let len = min(max(jsonInt(p, "len", fallback: 16), 1), 4096)
            var bytes = [UInt8](repeating: 0, count: len)
            _ = SecRandomCopyBytes(kSecRandomDefault, len, &bytes)
            return ["base64": Data(bytes).base64EncodedString()]

        case "crypto_uuid":
            return UUID().uuidString.lowercased()

        case "parse_url":
            return parseUrl((p["url"] as? String) ?? "")

        case "net_multipart":
            return buildMultipart((p["fields"] as? [[String: Any]]) ?? [])

        default:
            return nil
        }
    }

    private static func hashData(alg: String, data: Data) -> Data {
        switch alg {
        case "md5":
            return Data(Insecure.MD5.hash(data: data))
        case "sha1", "sha-1":
            return Data(Insecure.SHA1.hash(data: data))
        case "sha512", "sha-512":
            return Data(SHA512.hash(data: data))
        default:
            return Data(SHA256.hash(data: data))
        }
    }

    private static func hmacData(alg: String, key: Data, data: Data) -> Data {
        let ccAlg: CCHmacAlgorithm
        let len: Int
        switch alg {
        case "md5":
            ccAlg = CCHmacAlgorithm(kCCHmacAlgMD5); len = Int(CC_MD5_DIGEST_LENGTH)
        case "sha1", "sha-1":
            ccAlg = CCHmacAlgorithm(kCCHmacAlgSHA1); len = Int(CC_SHA1_DIGEST_LENGTH)
        case "sha512", "sha-512":
            ccAlg = CCHmacAlgorithm(kCCHmacAlgSHA512); len = Int(CC_SHA512_DIGEST_LENGTH)
        default:
            ccAlg = CCHmacAlgorithm(kCCHmacAlgSHA256); len = Int(CC_SHA256_DIGEST_LENGTH)
        }
        var out = [UInt8](repeating: 0, count: len)
        key.withUnsafeBytes { keyPtr in
            data.withUnsafeBytes { dataPtr in
                CCHmac(ccAlg, keyPtr.baseAddress, key.count, dataPtr.baseAddress, data.count, &out)
            }
        }
        return Data(out)
    }

    private static func handleSymmetric(_ p: [String: Any]) throws -> Any {
        let family = ((p["family"] as? String) ?? "aes").lowercased()
        let encrypt = (p["encrypt"] as? Bool) ?? true
        let mode = ((p["mode"] as? String) ?? "cbc").lowercased()
        let padding = (p["padding"] as? Bool) ?? true
        let data = decodeHostBytes(p["data"])
        let key = decodeHostBytes(p["key"])
        let iv = (p["iv"] is NSNull || p["iv"] == nil) ? nil : decodeHostBytes(p["iv"])
        let aad = (p["aad"] is NSNull || p["aad"] == nil) ? nil : decodeHostBytes(p["aad"])
        let tag = (p["tag"] is NSNull || p["tag"] == nil) ? nil : decodeHostBytes(p["tag"])
        let output = (p["output"] as? String) ?? "bytes"

        if family == "aes" && mode == "gcm" {
            let symKey = SymmetricKey(data: key)
            let nonceData = iv ?? Data(repeating: 0, count: 12)
            let nonce = try AES.GCM.Nonce(data: nonceData)
            if encrypt {
                let sealed = try (aad != nil && !(aad!.isEmpty)
                    ? AES.GCM.seal(data, using: symKey, nonce: nonce, authenticating: aad!)
                    : AES.GCM.seal(data, using: symKey, nonce: nonce))
                var combined = Data()
                combined.append(sealed.ciphertext)
                combined.append(sealed.tag)
                return formatOutput(combined, output: output)
            } else {
                let ct: Data
                let authTag: Data
                if let tag, !tag.isEmpty {
                    ct = data; authTag = tag
                } else if data.count >= 16 {
                    ct = data.prefix(data.count - 16)
                    authTag = data.suffix(16)
                } else {
                    throw NSError(domain: "CodaCrypto", code: 1, userInfo: [NSLocalizedDescriptionKey: "AES-GCM 密文长度不足"])
                }
                let box = try AES.GCM.SealedBox(nonce: nonce, ciphertext: ct, tag: authTag)
                let plain = try (aad != nil && !(aad!.isEmpty)
                    ? AES.GCM.open(box, using: symKey, authenticating: aad!)
                    : AES.GCM.open(box, using: symKey))
                return formatOutput(plain, output: output)
            }
        }

        let alg: CCAlgorithm
        let blockSize: Int
        switch family {
        case "des": alg = CCAlgorithm(kCCAlgorithmDES); blockSize = kCCBlockSizeDES
        case "3des": alg = CCAlgorithm(kCCAlgorithm3DES); blockSize = kCCBlockSize3DES
        default: alg = CCAlgorithm(kCCAlgorithmAES); blockSize = kCCBlockSizeAES128
        }

        let op = CCOperation(encrypt ? kCCEncrypt : kCCDecrypt)
        if mode == "ctr" {
            var cryptor: CCCryptorRef?
            let ivBytes = [UInt8](iv ?? Data(repeating: 0, count: blockSize))
            let keyBytes = [UInt8](key)
            let status = CCCryptorCreateWithMode(
                op,
                CCMode(kCCModeCTR),
                alg,
                CCPadding(ccNoPadding),
                ivBytes,
                keyBytes,
                keyBytes.count,
                nil,
                0,
                0,
                CCModeOptions(kCCModeOptionCTR_BE),
                &cryptor
            )
            guard status == kCCSuccess, let cryptor else {
                throw NSError(domain: "CodaCrypto", code: 2, userInfo: [NSLocalizedDescriptionKey: "CTR 初始化失败: \(status)"])
            }
            defer { CCCryptorRelease(cryptor) }
            var outBuf = [UInt8](repeating: 0, count: data.count + blockSize)
            var outLen = 0
            let inputBytes = [UInt8](data)
            let updStatus = CCCryptorUpdate(cryptor, inputBytes, inputBytes.count, &outBuf, outBuf.count, &outLen)
            guard updStatus == kCCSuccess else {
                throw NSError(domain: "CodaCrypto", code: 3, userInfo: [NSLocalizedDescriptionKey: "CTR 执行失败: \(updStatus)"])
            }
            return formatOutput(Data(outBuf.prefix(outLen)), output: output)
        }

        var options: CCOptions = 0
        if mode == "ecb" { options |= CCOptions(kCCOptionECBMode) }
        if padding { options |= CCOptions(kCCOptionPKCS7Padding) }
        let inputBytes = [UInt8](data)
        let keyBytes = [UInt8](key)
        let ivBytes = mode == "ecb" ? nil : [UInt8](iv ?? Data(repeating: 0, count: blockSize))
        var outBuf = [UInt8](repeating: 0, count: inputBytes.count + blockSize)
        var outLen = 0
        let status = CCCrypt(
            op,
            alg,
            options,
            keyBytes,
            keyBytes.count,
            ivBytes,
            inputBytes,
            inputBytes.count,
            &outBuf,
            outBuf.count,
            &outLen
        )
        guard status == kCCSuccess else {
            throw NSError(domain: "CodaCrypto", code: 4, userInfo: [NSLocalizedDescriptionKey: "对称加解密失败: \(status)"])
        }
        return formatOutput(Data(outBuf.prefix(outLen)), output: output)
    }

    private static func handleRsaEncrypt(_ p: [String: Any]) throws -> Any {
        let data = decodeHostBytes(p["data"])
        let pem = ((p["publicKey"] as? String) ?? "")
            .replacingOccurrences(of: "-----BEGIN PUBLIC KEY-----", with: "")
            .replacingOccurrences(of: "-----END PUBLIC KEY-----", with: "")
            .replacingOccurrences(of: "-----BEGIN RSA PUBLIC KEY-----", with: "")
            .replacingOccurrences(of: "-----END RSA PUBLIC KEY-----", with: "")
            .filter { !$0.isWhitespace }
        guard let der = Data(base64Encoded: pem) else {
            throw NSError(domain: "CodaCrypto", code: 5, userInfo: [NSLocalizedDescriptionKey: "无效 RSA 公钥"])
        }
        let attrs: [String: Any] = [
            kSecAttrKeyType as String: kSecAttrKeyTypeRSA,
            kSecAttrKeyClass as String: kSecAttrKeyClassPublic,
        ]
        var err: Unmanaged<CFError>?
        guard let secKey = SecKeyCreateWithData(der as CFData, attrs as CFDictionary, &err) else {
            throw NSError(domain: "CodaCrypto", code: 6, userInfo: [NSLocalizedDescriptionKey: "解析 RSA 公钥失败"])
        }
        let padStr = ((p["padding"] as? String) ?? "pkcs1").lowercased()
        let alg: SecKeyAlgorithm
        switch padStr {
        case "none", "nopadding": alg = .rsaEncryptionRaw
        case "oaep": alg = .rsaEncryptionOAEPSHA1
        default: alg = .rsaEncryptionPKCS1
        }
        guard let encrypted = SecKeyCreateEncryptedData(secKey, alg, data as CFData, &err) as Data? else {
            throw NSError(domain: "CodaCrypto", code: 7, userInfo: [NSLocalizedDescriptionKey: "RSA 加密失败"])
        }
        return formatOutput(encrypted, output: (p["output"] as? String) ?? "bytes")
    }

    private static func inflateBytes(_ data: Data, format: String) throws -> Data {
        if data.isEmpty { return Data() }
        let bytes = [UInt8](data)
        if format == "gzip" || (bytes.count >= 10 && bytes[0] == 0x1F && bytes[1] == 0x8B) {
            var pos = 10
            let flg = bytes[3]
            if (flg & 0x04) != 0, pos + 2 <= bytes.count {
                let xlen = Int(bytes[pos]) | (Int(bytes[pos + 1]) << 8)
                pos += 2 + xlen
            }
            if (flg & 0x08) != 0 {
                while pos < bytes.count && bytes[pos] != 0 { pos += 1 }
                pos += 1
            }
            if (flg & 0x10) != 0 {
                while pos < bytes.count && bytes[pos] != 0 { pos += 1 }
                pos += 1
            }
            if (flg & 0x02) != 0 { pos += 2 }
            guard pos < bytes.count - 8 else { return Data() }
            let raw = Data(bytes[pos..<(bytes.count - 8)])
            return try PluginZipInstaller.rawInflate(raw)
        }
        if format == "raw" {
            return try PluginZipInstaller.rawInflate(data)
        }
        // zlib 头部（2 字节 + 可选 4 字节字典）
        if bytes.count > 6 && (bytes[0] & 0x0F) == 8 {
            let start = (bytes[1] & 0x20) != 0 ? 6 : 2
            if start < bytes.count - 4 {
                if let ok = try? PluginZipInstaller.rawInflate(Data(bytes[start..<(bytes.count - 4)])) {
                    return ok
                }
            }
        }
        return try PluginZipInstaller.rawInflate(data)
    }

    private static func deflateBytes(_ data: Data, format: String) throws -> Data {
        let raw = try PluginZipInstaller.rawDeflate(data)
        if format == "raw" { return raw }
        if format == "gzip" {
            var out = Data([0x1F, 0x8B, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03])
            out.append(raw)
            let crc = PluginZipInstaller.crc32(data)
            let size = UInt32(truncatingIfNeeded: data.count)
            for v in [crc, size] {
                out.append(UInt8(v & 0xFF))
                out.append(UInt8((v >> 8) & 0xFF))
                out.append(UInt8((v >> 16) & 0xFF))
                out.append(UInt8((v >> 24) & 0xFF))
            }
            return out
        }
        // zlib 包装（78 9C + raw deflate + Adler-32 大端）
        var out = Data([0x78, 0x9C])
        out.append(raw)
        var s1: UInt32 = 1
        var s2: UInt32 = 0
        for b in data {
            s1 = (s1 + UInt32(b)) % 65521
            s2 = (s2 + s1) % 65521
        }
        let adler = (s2 << 16) | s1
        out.append(UInt8((adler >> 24) & 0xFF))
        out.append(UInt8((adler >> 16) & 0xFF))
        out.append(UInt8((adler >> 8) & 0xFF))
        out.append(UInt8(adler & 0xFF))
        return out
    }

    private static func parseUrl(_ raw: String) -> [String: Any] {
        guard let comps = URLComponents(string: raw) else {
            return ["protocol": "https:", "hostname": "", "host": "", "port": "", "pathname": "/", "search": "", "hash": "", "origin": ""]
        }
        let scheme = (comps.scheme ?? "https").lowercased()
        let hostname = comps.host ?? ""
        let portStr = comps.port.map(String.init) ?? ""
        let host = portStr.isEmpty ? hostname : "\(hostname):\(portStr)"
        let pathname = comps.percentEncodedPath.isEmpty ? "/" : comps.percentEncodedPath
        let search = comps.percentEncodedQuery.map { "?\($0)" } ?? ""
        let hash = comps.percentEncodedFragment.map { "#\($0)" } ?? ""
        return [
            "protocol": "\(scheme):",
            "hostname": hostname,
            "host": host,
            "port": portStr,
            "pathname": pathname,
            "search": search,
            "hash": hash,
            "origin": "\(scheme)://\(host)",
        ]
    }

    private static func buildMultipart(_ fields: [[String: Any]]) -> [String: Any] {
        let boundary = "----CodaOmniBoundary\(UUID().uuidString.replacingOccurrences(of: "-", with: ""))"
        var out = Data()
        for f in fields {
            let name = jsonStr(f, "name")
            let filename = jsonStr(f, "filename")
            let ct = jsonStr(f, "contentType")
            let val = decodeHostBytes(f["value"])
            out.append(Data("--\(boundary)\r\n".utf8))
            if !filename.isEmpty {
                out.append(Data("Content-Disposition: form-data; name=\"\(name)\"; filename=\"\(filename)\"\r\n".utf8))
            } else {
                out.append(Data("Content-Disposition: form-data; name=\"\(name)\"\r\n".utf8))
            }
            if !ct.isEmpty { out.append(Data("Content-Type: \(ct)\r\n".utf8)) }
            out.append(Data("\r\n".utf8))
            out.append(val)
            out.append(Data("\r\n".utf8))
        }
        out.append(Data("--\(boundary)--\r\n".utf8))
        return ["boundary": boundary, "base64": out.base64EncodedString()]
    }
}
