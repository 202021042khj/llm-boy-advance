//! Bridge-made system lines in the ROM UI language (spec §5.11: "Rust가 만드는 시스템 줄은
//! Rust가 같은 언어로 지역화한다"). ui_lang: 0 ko, 1 en, 2 ja.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Msg { StopFirst, NoModel, ChatNotFound, ModelRestored, ModelMissing, NoResponse, Stalled, KeyRejected, AddKey, RateLimited, CannotReach, ProviderError, TextTools, NoToolCall, ChatDeleted, ChatRenamed }

pub fn l10n(lang: u8, m: Msg) -> String {
    let (ko, en, ja) = match m {
        Msg::StopFirst => ("먼저 에이전트를 멈추세요", "Stop the agent first", "先にエージェントを停止してください"),
        Msg::NoModel => ("모델이 선택되지 않았습니다", "No model selected", "モデルが選択されていません"),
        Msg::ChatNotFound => ("대화를 찾을 수 없습니다", "Chat not found", "チャットが見つかりません"),
        Msg::ModelRestored => ("모델 복원", "Model restored", "モデルを復元"),
        Msg::ModelMissing => ("모델 없음", "Model unavailable", "モデルなし"),
        Msg::NoResponse => ("모델 응답 없음", "No response from model", "モデルの応答なし"),
        Msg::Stalled => ("모델이 응답을 멈췄습니다", "Model stopped responding", "モデルの応答が止まりました"),
        Msg::KeyRejected => ("키가 거부되었습니다", "Key rejected", "キーが拒否されました"),
        Msg::AddKey => ("데스크톱에서 키를 추가하세요", "Add a key on desktop", "デスクトップでキーを追加してください"),
        Msg::RateLimited => ("요청 한도 초과", "Rate limited", "レート制限中"),
        Msg::CannotReach => ("모델에 연결할 수 없습니다", "Cannot reach model", "モデルに接続できません"),
        Msg::ProviderError => ("제공자 오류", "Provider error", "プロバイダエラー"),
        Msg::TextTools => ("도구 미지원 모델: 텍스트 도구 사용", "Model has no tool support: using text tools", "ツール非対応モデル：テキストツールを使用"),
        Msg::ChatDeleted => ("대화를 삭제했습니다", "Chat deleted", "チャットを削除しました"),
        Msg::ChatRenamed => ("대화 이름을 바꿨습니다", "Chat renamed", "チャット名を変更しました"),
        Msg::NoToolCall => ("모델이 도구를 호출하지 않음: 텍스트 도구로 전환", "Model did not call tools: switching to text tools", "ツール呼び出しなし：テキストツールに切替"),
    };
    match lang { 0 => ko, 2 => ja, _ => en }.to_string()
}

/// M7: agent/bridge toasts that are produced in English (agent loop, engine) → ROM UI language.
/// Unknown strings pass through unchanged.
pub fn toast(lang: u8, en: &str) -> String {
    if lang == 1 { return en.to_string(); }
    const T: &[(&str, &str, &str)] = &[
        ("Model has no tool support: using text tools", "도구 미지원 모델: 텍스트 도구 사용", "ツール非対応モデル：テキストツールを使用"),
        ("Model did not call tools: switching to text tools", "모델이 도구를 호출하지 않음: 텍스트 도구로 전환", "ツール呼び出しなし：テキストツールに切替"),
        ("tool call not understood; asking again", "도구 호출을 이해하지 못함: 다시 요청", "ツール呼び出しを解釈できません：再要求"),
        ("rules reset (build files changed)", "규칙 초기화(빌드 파일 변경)", "ルールをリセット（ビルドファイル変更）"),
        ("Asked the agent why", "에이전트에게 이유를 물었습니다", "エージェントに理由を尋ねました"),
        ("Rule revoked", "규칙 해제됨", "ルールを取り消しました"),
        ("Plan approved: Agent mode", "계획 승인: 에이전트 모드", "計画承認：エージェントモード"),
        ("Context is small; nothing to compact", "컨텍스트가 작아 압축할 것이 없습니다", "コンテキストが小さく圧縮不要です"),
        ("synthetic input detected", "합성 입력 감지됨", "合成入力を検出"),
        ("Agent-Edit: set on desktop", "Agent-Edit: 데스크톱에서 설정", "Agent-Edit：デスクトップで設定"),
    ];
    let pick = |ko: &str, ja: &str| if lang == 2 { ja.to_string() } else { ko.to_string() };
    if let Some((_, ko, ja)) = T.iter().find(|(e, _, _)| *e == en) { return pick(ko, ja); }
    if let Some(rest) = en.strip_prefix("Auto-allow: ") {
        let (kind, sc) = rest.split_once(' ').unwrap_or((rest, ""));
        let k = match (kind, lang) { ("run", 2) => "実行", ("fetch", 2) => "取得", ("edit", 2) => "編集", ("run", _) => "실행", ("fetch", _) => "가져오기", ("edit", _) => "편집", (o, _) => o };
        return if lang == 2 { format!("自動許可：{k} {sc}") } else { format!("자동 허용: {k} {sc}") };
    }
    en.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn three_languages() {
        assert_eq!(l10n(1, Msg::NoModel), "No model selected");
        assert!(l10n(0, Msg::NoModel).contains("모델"));
        assert!(l10n(2, Msg::NoModel).contains("モデル"));
    }
    #[test]
    fn agent_toasts_localized() {
        assert_eq!(toast(1, "Rule revoked"), "Rule revoked");
        assert_eq!(toast(0, "Rule revoked"), "규칙 해제됨");
        assert!(toast(2, "Auto-allow: run cargo").starts_with("自動許可：実行"));
        assert_eq!(toast(0, "something else"), "something else");
    }
}
