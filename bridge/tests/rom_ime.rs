//! M4: ROM input methods (rom/src/text/ime.c compiled for the host): 두벌식 automaton and kana
//! preedit transforms. Run: cargo test --features romtext --test rom_ime
#![cfg(feature = "romtext")]
use lba_bridge::romtext::{hangul_type, kana_modify};

#[test]
fn hangul_dubeolsik() {
    let cases = [
        ("ㅎㅏㄴㄱㅡㄹ", "한글"),
        ("ㄷㅏㄹㄱㅇㅣ", "닭이"),          // compound jong ㄺ then split → 닭 + 이
        ("ㄷㅏㄹㄱㅏ", "달가"),            // ㄺ + vowel → 달 + 가
        ("ㅇㅏㄴㅈㅏ", "안자"),
        ("ㅇㅏㄴㅈ", "앉"),
        ("ㄱㅗㅏㅇ", "광"),                // ㅗ+ㅏ = ㅘ
        ("ㅇㅡㅣㅅㅏ", "의사"),
        ("ㄱㄱ", "ㄱㄱ"),                  // no auto double consonant in 두벌식
        ("ㄲㅏㅂㅅ", "깞"),
        ("ㅂㅏㅂ\u{8}\u{8}ㅗ", "보"),        // backspace un-composes jamo by jamo
        ("ㅎㅏㄴ\u{8}\u{8}\u{8}\u{8}", ""),  // then deletes nothing more
        ("ㅏㅏ", "ㅏㅏ"),
        ("ㄸㅏㄸ", "따ㄸ"),                // ㄸ cannot be a final consonant
        ("ㅇㅣㅂㄴㅣㄷㅏ", "입니다"),
        ("ㅅㅏㄹㅁ\u{8}ㅁ", "삶"),
    ];
    for (k, want) in cases { assert_eq!(hangul_type(k), want, "{k:?}"); }
}

#[test]
fn hangul_no_double_commit() {
    // each committed syllable appears exactly once while typing a sentence key by key
    let s = "ㄷㅜㅂㅓㄹㅅㅣㄱ ㅇㅣㅂㄹㅕㄱ";
    let out = hangul_type(&s.replace(' ', ""));
    assert_eq!(out, "두벌식입력");
}

#[test]
fn kana_modifiers() {
    let d = 1; let h = 2; let s = 3;
    assert_eq!(kana_modify('か', d), 'が'); assert_eq!(kana_modify('が', d), 'か');
    assert_eq!(kana_modify('は', d), 'ば'); assert_eq!(kana_modify('は', h), 'ぱ'); assert_eq!(kana_modify('ば', h), 'ぱ'); assert_eq!(kana_modify('ぱ', h), 'は');
    assert_eq!(kana_modify('つ', s), 'っ'); assert_eq!(kana_modify('っ', d), 'づ'); assert_eq!(kana_modify('や', s), 'ゃ'); assert_eq!(kana_modify('あ', s), 'ぁ');
    assert_eq!(kana_modify('う', d), 'ゔ'); assert_eq!(kana_modify('と', d), 'ど');
    assert_eq!(kana_modify('カ', d), 'ガ'); assert_eq!(kana_modify('ツ', s), 'ッ'); assert_eq!(kana_modify('ハ', h), 'パ'); assert_eq!(kana_modify('カ', s), 'ヵ');
    assert_eq!(kana_modify('ん', d), 'ん');
}
