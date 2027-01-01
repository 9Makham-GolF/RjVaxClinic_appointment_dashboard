// RJ.VaxClinic WebAuthn (Passkey & Biometrics) + Cryptographic Signature Verifier + CSPRNG Helper
// Pure browser WebAuthn Level 2 + WebCrypto API — zero external dependencies, strict CSP compliant.
(function () {
  "use strict";

  function toBase64Url(buf) {
    const bytes = new Uint8Array(buf);
    let bin = "";
    for (let i = 0; i < bytes.length; i++) {
      bin += String.fromCharCode(bytes[i]);
    }
    return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  }

  function fromBase64Url(str) {
    const norm = str.replace(/-/g, "+").replace(/_/g, "/");
    const pad = norm.length % 4 === 0 ? "" : "=".repeat(4 - (norm.length % 4));
    const bin = atob(norm + pad);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) {
      bytes[i] = bin.charCodeAt(i);
    }
    return bytes;
  }

  function bytesEqual(a, b) {
    if (a.length !== b.length) return false;
    let diff = 0;
    for (let i = 0; i < a.length; i++) {
      diff |= a[i] ^ b[i];
    }
    return diff === 0;
  }

  function detectDeviceInfo() {
    const ua = navigator.userAgent || "";
    let os = "Unknown OS";
    if (/Android/i.test(ua)) os = "Android";
    else if (/iPhone|iPad|iPod/i.test(ua)) os = "iOS";
    else if (/Windows/i.test(ua)) os = "Windows";
    else if (/Macintosh|Mac OS X/i.test(ua)) os = "macOS";
    else if (/Linux/i.test(ua)) os = "Linux";

    let browser = "Browser";
    if (/Edg\//i.test(ua)) browser = "Edge";
    else if (/Chrome\//i.test(ua)) browser = "Chrome";
    else if (/Safari\//i.test(ua) && !/Chrome\//i.test(ua)) browser = "Safari";
    else if (/Firefox\//i.test(ua)) browser = "Firefox";

    return os + " • " + browser;
  }

  function isSupported() {
    return Boolean(
      window.isSecureContext &&
      window.PublicKeyCredential &&
      navigator.credentials &&
      typeof navigator.credentials.create === "function" &&
      typeof navigator.credentials.get === "function" &&
      window.crypto &&
      window.crypto.subtle
    );
  }

  function randomBase32(byteLen) {
    const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    const bytes = new Uint8Array(byteLen || 20);
    crypto.getRandomValues(bytes);
    let bits = 0;
    let value = 0;
    let out = "";
    for (let i = 0; i < bytes.length; i++) {
      value = (value << 8) | bytes[i];
      bits += 8;
      while (bits >= 5) {
        out += alphabet[(value >>> (bits - 5)) & 31];
        bits -= 5;
      }
    }
    if (bits > 0) {
      out += alphabet[(value << (5 - bits)) & 31];
    }
    return out;
  }

  // Convert ASN.1 DER ECDSA signature (WebAuthn ES256) into raw 64-byte IEEE P1363 (r || s) for WebCrypto
  function derToP1363(derBytes) {
    if (derBytes.length === 64) return derBytes;
    let offset = 0;
    if (derBytes[offset++] !== 0x30) {
      throw new Error("รูปแบบลายเซ็น ECDSA ไม่ถูกต้อง");
    }
    const seqLen = derBytes[offset++];
    if (seqLen & 0x80) {
      offset += seqLen & 0x7f;
    }
    if (derBytes[offset++] !== 0x02) {
      throw new Error("รูปแบบค่า r ในลายเซ็นไม่ถูกต้อง");
    }
    const rLen = derBytes[offset++];
    const rBytes = derBytes.slice(offset, offset + rLen);
    offset += rLen;

    if (derBytes[offset++] !== 0x02) {
      throw new Error("รูปแบบค่า s ในลายเซ็นไม่ถูกต้อง");
    }
    const sLen = derBytes[offset++];
    const sBytes = derBytes.slice(offset, offset + sLen);

    function to32(b) {
      let start = 0;
      while (start < b.length && b[start] === 0) start++;
      const trimmed = b.slice(start);
      if (trimmed.length > 32) {
        throw new Error("ขนาดลายเซ็น ECDSA ไม่ถูกต้อง");
      }
      const out = new Uint8Array(32);
      out.set(trimmed, 32 - trimmed.length);
      return out;
    }

    const sig = new Uint8Array(64);
    sig.set(to32(rBytes), 0);
    sig.set(to32(sBytes), 32);
    return sig;
  }

  async function verifyWebAuthnSignature(publicKeySpkiB64, alg, authDataBuf, clientDataBuf, signatureBuf) {
    const spkiBytes = fromBase64Url(publicKeySpkiB64);
    const clientHash = new Uint8Array(await crypto.subtle.digest("SHA-256", clientDataBuf));
    const authData = new Uint8Array(authDataBuf);
    const signedPayload = new Uint8Array(authData.length + clientHash.length);
    signedPayload.set(authData, 0);
    signedPayload.set(clientHash, authData.length);

    if (alg === -7 || alg === 0) {
      // ES256 (ECDSA P-256 + SHA-256)
      const pubKey = await crypto.subtle.importKey(
        "spki",
        spkiBytes,
        { name: "ECDSA", namedCurve: "P-256" },
        false,
        ["verify"]
      );
      const rawSig = derToP1363(new Uint8Array(signatureBuf));
      return await crypto.subtle.verify(
        { name: "ECDSA", hash: "SHA-256" },
        pubKey,
        rawSig,
        signedPayload
      );
    }

    if (alg === -257) {
      // RS256 (RSASSA-PKCS1-v1_5 + SHA-256)
      const pubKey = await crypto.subtle.importKey(
        "spki",
        spkiBytes,
        { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" },
        false,
        ["verify"]
      );
      return await crypto.subtle.verify(
        { name: "RSASSA-PKCS1-v1_5" },
        pubKey,
        new Uint8Array(signatureBuf),
        signedPayload
      );
    }

    throw new Error("ไม่รองรับอัลกอริทึม Public Key (" + alg + ")");
  }

  async function registerPasskey(rpName, userName, displayName, existingIdsJson) {
    if (!isSupported()) {
      throw new Error("เบราว์เซอร์หรือการเชื่อมต่อนี้ไม่รองรับ Passkey / Biometrics (ต้องใช้งานผ่าน HTTPS)");
    }
    const existingIds = JSON.parse(existingIdsJson || "[]");
    const challenge = new Uint8Array(32);
    crypto.getRandomValues(challenge);

    const userId = new Uint8Array(16);
    crypto.getRandomValues(userId);

    const publicKey = {
      challenge: challenge,
      rp: {
        name: rpName || "RJ.VaxClinic",
        id: window.location.hostname,
      },
      user: {
        id: userId,
        name: userName || "admin",
        displayName: displayName || "Admin (RJ.VaxClinic)",
      },
      pubKeyCredParams: [
        { type: "public-key", alg: -7 },   // ES256
        { type: "public-key", alg: -257 }, // RS256
      ],
      authenticatorSelection: {
        authenticatorAttachment: "platform",
        userVerification: "required",
        residentKey: "preferred",
        requireResidentKey: false,
      },
      timeout: 60000,
      attestation: "none",
      excludeCredentials: existingIds.map(function (id) {
        return { type: "public-key", id: fromBase64Url(id) };
      }),
    };

    const cred = await navigator.credentials.create({ publicKey: publicKey });
    if (!cred || !cred.rawId || !cred.response) {
      throw new Error("ไม่ได้รับข้อมูล Passkey จากอุปกรณ์");
    }

    let spkiB64 = "";
    let alg = -7;
    if (typeof cred.response.getPublicKey === "function") {
      const spkiBuf = cred.response.getPublicKey();
      if (spkiBuf) {
        spkiB64 = toBase64Url(spkiBuf);
      }
    }
    if (typeof cred.response.getPublicKeyAlgorithm === "function") {
      alg = cred.response.getPublicKeyAlgorithm();
    }

    return JSON.stringify({
      id: toBase64Url(cred.rawId),
      publicKeySpki: spkiB64,
      alg: alg,
      deviceInfo: detectDeviceInfo(),
    });
  }

  async function authenticatePasskey(allowedCredsJson) {
    if (!isSupported()) {
      throw new Error("เบราว์เซอร์หรืออุปกรณ์นี้ไม่รองรับ Passkey / Biometrics");
    }
    const allowedCreds = JSON.parse(allowedCredsJson || "[]");
    if (!allowedCreds.length) {
      throw new Error("ยังไม่มีอุปกรณ์ที่เปิดใช้งาน Passkey / Biometrics ในระบบ");
    }

    const challenge = new Uint8Array(32);
    crypto.getRandomValues(challenge);
    const expectedChallenge = toBase64Url(challenge);

    const publicKey = {
      challenge: challenge,
      rpId: window.location.hostname,
      allowCredentials: allowedCreds.map(function (c) {
        return { type: "public-key", id: fromBase64Url(c.id) };
      }),
      userVerification: "required",
      timeout: 60000,
    };

    const assertion = await navigator.credentials.get({ publicKey: publicKey });
    if (!assertion || !assertion.response) {
      throw new Error("ยกเลิกการยืนยันตัวตนด้วย Passkey / Biometrics");
    }

    const matchedId = toBase64Url(assertion.rawId);
    const matchedCred = allowedCreds.find(function (c) {
      return c.id === matchedId;
    });
    if (!matchedCred) {
      throw new Error("อุปกรณ์หรือ Passkey นี้ไม่ได้รับอนุญาตสิทธิ์ผู้ดูแลระบบ");
    }

    // 1. Verify clientDataJSON (type, challenge, origin)
    const clientJson = JSON.parse(new TextDecoder().decode(assertion.response.clientDataJSON));
    if (
      clientJson.type !== "webauthn.get" ||
      clientJson.challenge !== expectedChallenge ||
      clientJson.origin !== window.location.origin
    ) {
      throw new Error("ข้อมูลการยืนยันตัวตน WebAuthn ไม่ตรงกับคำขอ");
    }

    // 2. Verify authenticatorData rpIdHash (bytes 0..32) + flags UP (0x01) & UV (0x04)
    const authData = new Uint8Array(assertion.response.authenticatorData);
    if (authData.length < 37 || (authData[32] & 0x05) !== 0x05) {
      throw new Error("อุปกรณ์ไม่ได้ยืนยันตัวตนผู้ใช้ (Biometrics / PIN)");
    }
    const expectedRpHash = new Uint8Array(
      await crypto.subtle.digest("SHA-256", new TextEncoder().encode(window.location.hostname))
    );
    if (!bytesEqual(authData.slice(0, 32), expectedRpHash)) {
      throw new Error("โดเมนของ Passkey (rpIdHash) ไม่ตรงกับระบบ");
    }

    // 3. Cryptographic Public Key Signature Verification (ECDSA P-256 / RS256)
    if (matchedCred.publicKeySpki && matchedCred.publicKeySpki.length > 0) {
      const sigOk = await verifyWebAuthnSignature(
        matchedCred.publicKeySpki,
        matchedCred.alg || -7,
        assertion.response.authenticatorData,
        assertion.response.clientDataJSON,
        assertion.response.signature
      );
      if (!sigOk) {
        throw new Error("ลายเซ็นดิจิทัลของ Passkey ไม่ถูกต้อง — ปฏิเสธการเข้าสู่ระบบ");
      }
    }

    return matchedId;
  }

  window.RjVaxWebAuthn = {
    isSupported: isSupported,
    randomBase32: randomBase32,
    detectDeviceInfo: detectDeviceInfo,
    registerPasskey: registerPasskey,
    authenticatePasskey: authenticatePasskey,
  };
})();
