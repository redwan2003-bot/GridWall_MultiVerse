//! Deterministic greedy/balanced wrapper for the inline Swiss date stream.

/// Single inline date token (e.g., `01, Friday/`) with highlight state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateTokenSpan {
    pub day: u8,
    pub text: String,
    pub is_today: bool,
}

/// Wraps `tokens` into lines fitting inside `max_width` using `measure` width queries.
///
/// Uses a deterministic greedy pass followed by a balanced width-target pass when multiple
/// lines are needed, avoiding awkward single-token orphan lines on the bottom row.
pub fn wrap_date_tokens<F>(
    tokens: &[DateTokenSpan],
    max_width: f32,
    mut measure: F,
) -> Vec<Vec<DateTokenSpan>>
where
    F: FnMut(&str) -> f32,
{
    if tokens.is_empty() {
        return Vec::new();
    }
    let limit = max_width.max(1.0);
    let space_w = measure(" ").max(1.0);
    let widths: Vec<f32> = tokens.iter().map(|t| measure(&t.text).max(0.0)).collect();

    let greedy = greedy_wrap(tokens, &widths, space_w, limit);
    if greedy.len() <= 1 {
        return greedy;
    }

    // Balance line widths gently across the same line count so the final line isn't an orphan.
    let target_lines = greedy.len();
    let total_w: f32 = widths.iter().sum::<f32>() + space_w * tokens.len().saturating_sub(1) as f32;
    let ideal = (total_w / target_lines as f32).clamp(1.0, limit);
    let balanced = greedy_wrap(tokens, &widths, space_w, (ideal * 1.08).min(limit));
    if balanced.len() == target_lines {
        balanced
    } else {
        greedy
    }
}

fn greedy_wrap(
    tokens: &[DateTokenSpan],
    widths: &[f32],
    space_w: f32,
    limit: f32,
) -> Vec<Vec<DateTokenSpan>> {
    let mut lines: Vec<Vec<DateTokenSpan>> = Vec::new();
    let mut cur: Vec<DateTokenSpan> = Vec::new();
    let mut cur_w = 0.0f32;

    for (tok, &tw) in tokens.iter().zip(widths.iter()) {
        let needed = if cur.is_empty() { tw } else { space_w + tw };
        if !cur.is_empty() && cur_w + needed > limit {
            lines.push(std::mem::take(&mut cur));
            cur_w = 0.0;
        }
        cur_w += if cur.is_empty() { tw } else { space_w + tw };
        cur.push(tok.clone());
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_deterministically_without_dropping_tokens() {
        let tokens: Vec<DateTokenSpan> = (1..=31)
            .map(|d| DateTokenSpan {
                day: d,
                text: format!("{d:02}, Monday/"),
                is_today: d == 15,
            })
            .collect();
        let lines = wrap_date_tokens(&tokens, 420.0, |s| s.chars().count() as f32 * 8.0);
        assert!(lines.len() >= 4);
        assert!(lines.len() <= 10);
        let flat: Vec<u8> = lines.iter().flatten().map(|t| t.day).collect();
        let expected: Vec<u8> = (1..=31).collect();
        assert_eq!(flat, expected);
    }
}
