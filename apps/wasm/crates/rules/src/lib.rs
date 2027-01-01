pub mod queries;

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::queries;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    pub fn canonicalize_rules(input: &str) -> Result<String, JsError> {
        Ok(queries::canonicalize_rules(input)?)
    }

    #[wasm_bindgen]
    pub fn destination_squares(board: &str, square: &str) -> Result<Vec<String>, JsError> {
        Ok(queries::destination_squares(board, square)?)
    }

    #[wasm_bindgen]
    pub fn position_preview(
        base: &str,
        moves: Vec<String>,
        rules: &str,
    ) -> Result<PositionPreview, JsError> {
        let tokens = moves.iter().flat_map(|text| text.split_ascii_whitespace());
        let preview = queries::position_preview(base, tokens, rules)?;
        Ok(preview_object(
            preview.sfen,
            preview.boards,
            preview.canonical_moves,
        ))
    }

    #[wasm_bindgen(inline_js = "
export function preview_object(sfen, boards, canonicalMoves) {
    return { sfen, boards, canonicalMoves };
}
")]
    extern "C" {
        fn preview_object(
            sfen: String,
            boards: Vec<String>,
            canonical_moves: Vec<String>,
        ) -> PositionPreview;
    }

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(typescript_type = "PositionPreview")]
        pub type PositionPreview;
    }

    #[wasm_bindgen(typescript_custom_section)]
    const POSITION_PREVIEW_TS: &str = r#"
export interface PositionPreview {
    sfen: string;
    boards: string[];
    canonicalMoves: string[];
}
"#;
}
