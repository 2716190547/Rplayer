import CryptoJS from "crypto-js";

const BASE62 = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const PRESET_KEY = "0CoJUm6Qyw8W8jud";
const IV = "0102030405060708";
const EAPI_KEY = "e82ckenh8dichen8";
const LINUX_API_KEY = "rFgB&h#%2?^eDg:Q";

const MODULUS_HEX =
  "00e0b509f6259df8642dba356645b47f1a91d75607b124e5f72a9b2b52227464abac8e00b4e4e37cb6779319220400eac61c8552301f80a7638459f47fb385a271cb73e2d403e9332ad194f13a18e38ffad043e46c55b18041042a5f64f2637f70ea0f85e45e8a371d6eac4026210719d96d7750ccc8e19fed0d2271869b73f99";
const RSA_EXPONENT = 65537n;
const RSA_MODULUS = BigInt("0x" + MODULUS_HEX);

/**
 * AES-CBC 加密 (WeAPI)
 */
function aesCbcEncrypt(text: string, keyStr: string): string {
  const key = CryptoJS.enc.Utf8.parse(keyStr);
  const iv = CryptoJS.enc.Utf8.parse(IV);
  const srcs = CryptoJS.enc.Utf8.parse(text);
  const encrypted = CryptoJS.AES.encrypt(srcs, key, {
    iv,
    mode: CryptoJS.mode.CBC,
    padding: CryptoJS.pad.Pkcs7,
  });
  return encrypted.toString();
}

/**
 * BigInt RSA 模幂加密 (WeAPI 专用)
 */
function rsaEncrypt(str: string): string {
  let hex = "";
  for (let i = 0; i < str.length; i++) {
    hex += str.charCodeAt(i).toString(16).padStart(2, "0");
  }
  const m = BigInt("0x" + hex);
  function modPow(base: bigint, exp: bigint, mod: bigint): bigint {
    let res = 1n;
    base = base % mod;
    while (exp > 0n) {
      if (exp % 2n === 1n) res = (res * base) % mod;
      base = (base * base) % mod;
      exp = exp / 2n;
    }
    return res;
  }
  const c = modPow(m, RSA_EXPONENT, RSA_MODULUS);
  return c.toString(16).padStart(256, "0");
}

/**
 * WeAPI 加密
 */
export function weapi(object: unknown): { params: string; encSecKey: string } {
  const text = typeof object === "object" ? JSON.stringify(object) : String(object);
  let secretKey = "";
  for (let i = 0; i < 16; i++) {
    secretKey += BASE62.charAt(Math.floor(Math.random() * 62));
  }
  const first = aesCbcEncrypt(text, PRESET_KEY);
  const params = aesCbcEncrypt(first, secretKey);
  const encSecKey = rsaEncrypt(secretKey.split("").reverse().join(""));
  return { params, encSecKey };
}

/**
 * EAPI 加密
 */
export function eapi(url: string, object: unknown): { params: string } {
  const text = typeof object === "object" ? JSON.stringify(object) : String(object);
  const message = `nobody${url}use${text}md5forencrypt`;
  const digest = CryptoJS.MD5(message).toString();
  const data = `${url}-36cd479b6b5-${text}-36cd479b6b5-${digest}`;

  const key = CryptoJS.enc.Utf8.parse(EAPI_KEY);
  const srcs = CryptoJS.enc.Utf8.parse(data);
  const encrypted = CryptoJS.AES.encrypt(srcs, key, {
    mode: CryptoJS.mode.ECB,
    padding: CryptoJS.pad.Pkcs7,
  });
  return { params: encrypted.ciphertext.toString().toUpperCase() };
}

/**
 * LinuxAPI 加密
 */
export function linuxapi(object: unknown): { eparams: string } {
  const text = typeof object === "object" ? JSON.stringify(object) : String(object);
  const key = CryptoJS.enc.Utf8.parse(LINUX_API_KEY);
  const srcs = CryptoJS.enc.Utf8.parse(text);
  const encrypted = CryptoJS.AES.encrypt(srcs, key, {
    mode: CryptoJS.mode.ECB,
    padding: CryptoJS.pad.Pkcs7,
  });
  return { eparams: encrypted.ciphertext.toString().toUpperCase() };
}
