// RJ.VaxClinic WebAuthn (Passkey & Biometrics) + CSPRNG Base32 Helper
// Pure browser WebAuthn Level 2 API — zero external dependencies, strict CSP compliant.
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

  function isSupported() {
    return Boolean(
      window.isSecureContext &&
      window.PublicKeyCredential &&
      navigator.credentials &&
      typeof navigator.credentials.create === "function" &&
      typeof navigator.credentials.get === "function"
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
    if (!cred || !cred.rawId) {
      throw new Error("ไม่ได้รับข้อมูล Passkey จากอุปกรณ์");
    }
    return toBase64Url(cred.rawId);
  }

  async function authenticatePasskey(allowedIdsJson) {
    if (!isSupported()) {
      throw new Error("เบราว์เซอร์หรืออุปกรณ์นี้ไม่รองรับ Passkey / Biometrics");
    }
    const allowedIds = JSON.parse(allowedIdsJson || "[]");
    if (!allowedIds.length) {
      throw new Error("ยังไม่ได้ลงทะเบียน Passkey / Biometrics ในระบบ");
    }

    const challenge = new Uint8Array(32);
    crypto.getRandomValues(challenge);
    const expectedChallenge = toBase64Url(challenge);

    const publicKey = {
      challenge: challenge,
      rpId: window.location.hostname,
      allowCredentials: allowedIds.map(function (id) {
        return { type: "public-key", id: fromBase64Url(id) };
      }),
      userVerification: "required",
      timeout: 60000,
    };

    const assertion = await navigator.credentials.get({ publicKey: publicKey });
    if (!assertion || !assertion.response) {
      throw new Error("ยกเลิกการยืนยันตัวตนด้วย Passkey / Biometrics");
    }

    const matchedId = toBase64Url(assertion.rawId);
    if (allowedIds.indexOf(matchedId) === -1) {
      throw new Error("Passkey นี้ไม่ได้ลงทะเบียนสิทธิ์ผู้ดูแลระบบ");
    }

    // Verify clientDataJSON (type, challenge, origin)
    const clientJson = JSON.parse(new TextDecoder().decode(assertion.response.clientDataJSON));
    if (
      clientJson.type !== "webauthn.get" ||
      clientJson.challenge !== expectedChallenge ||
      clientJson.origin !== window.location.origin
    ) {
      throw new Error("ข้อมูลการยืนยันตัวตน WebAuthn ไม่ตรงกับคำขอ");
    }

    // Verify authenticatorData flags: UP (0x01) + UV (0x04) = 0x05
    const authData = new Uint8Array(assertion.response.authenticatorData);
    if (authData.length < 37 || (authData[32] & 0x05) !== 0x05) {
      throw new Error("อุปกรณ์ไม่ได้ยืนยันตัวตนผู้ใช้ (Biometrics / PIN)");
    }

    return matchedId;
  }

  window.RjVaxWebAuthn = {
    isSupported: isSupported,
    randomBase32: randomBase32,
    registerPasskey: registerPasskey,
    authenticatePasskey: authenticatePasskey,
  };
})();
