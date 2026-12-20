//! Bridge-made system lines in the ROM UI language (spec §5.11: "Rust가 만드는 시스템 줄은
//! Rust가 같은 언어로 지역화한다"). ui_lang: 0 ko, 1 en, 2 ja.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Msg { StopFirst, NoModel, ChatNotFound, ModelRestored, ModelMissing, NoResponse, Stalled, KeyRejected, AddKey, RateLimited, CannotReach, ProviderError, TextTools, NoToolCall }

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
        Msg::NoToolCall => ("모델이 도구를 호출하지 않음: 텍스트 도구로 전환", "Model did not call tools: switching to text tools", "ツール呼び出しなし：テキストツールに切替"),
    };
    match lang { 0 => ko, 2 => ja, _ => en }.to_string()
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
}
