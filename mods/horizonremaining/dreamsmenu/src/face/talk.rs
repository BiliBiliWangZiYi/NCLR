// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The mouth of someone talking.

/// What the original has a face say to try it out.
const SAMPLE: &str = "Привіт! Як справи? Ось так я говорю: а, о, у, е, і... ";
const LETTERS_PER_SECOND: f32 = 18.0;

/// How wide and how high the mouth is open for a letter.
fn shape(letter: char) -> [f32; 2] {
    match letter.to_lowercase().next().unwrap_or(letter) {
        'a' | 'а' | 'я' => [0.9, 1.0],
        'b' | 'm' | 'p' | 'б' | 'м' | 'п' => [0.0, 0.0],
        'e' | 'е' | 'є' => [1.0, 0.6],
        'f' | 'v' | 'в' | 'ф' => [0.9, 0.12],
        'i' | 'y' | 'и' | 'ы' | 'і' | 'ї' => [1.0, 0.35],
        'o' | 'о' => [0.5, 0.85],
        'u' | 'w' | 'у' | 'ю' => [0.3, 0.5],
        other if other.is_alphabetic() => [0.75, 0.3],
        _ => [0.0, 0.0],
    }
}

/// The mouth of the sample, `time` seconds into it.
pub fn sample(time: f32) -> [f32; 2] {
    let at = (time * LETTERS_PER_SECOND) as usize % SAMPLE.chars().count();
    SAMPLE.chars().nth(at).map_or([0.0; 2], shape)
}

#[cfg(test)]
mod tests {
    #[test]
    fn opens_and_closes_the_mouth() {
        let shapes: Vec<_> = (0..60).map(|i| super::sample(i as f32 / 18.0 + 0.01)).collect();
        assert!(shapes.contains(&[0.0, 0.0]) && shapes.contains(&[0.9, 1.0]) && shapes.contains(&[0.5, 0.85]));
    }
}
