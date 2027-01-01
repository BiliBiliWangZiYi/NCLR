//! Minecraft language codes and the TranslateGemma language they use.
//!
//! Joke and unsupported languages fall back to their parent language.

#[derive(Clone, Copy, Debug)]
pub struct Language {
    pub mc: &'static str,
    pub tg: &'static str,
    pub tg_name: &'static str,
}

pub const LANGUAGES: &[Language] = &[
    Language {
        mc: "en_us",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "zh_cn",
        tg: "zh-Hans",
        tg_name: "Chinese (Simplified)",
    },
    Language {
        mc: "zh_tw",
        tg: "zh-Hant",
        tg_name: "Chinese (Traditional)",
    },
    Language {
        mc: "zh_hk",
        tg: "zh-Hant",
        tg_name: "Chinese (Traditional)",
    },
    Language {
        mc: "ja_jp",
        tg: "ja",
        tg_name: "Japanese",
    },
    Language {
        mc: "ko_kr",
        tg: "ko",
        tg_name: "Korean",
    },
    Language {
        mc: "es_es",
        tg: "es",
        tg_name: "Spanish",
    },
    Language {
        mc: "fr_fr",
        tg: "fr",
        tg_name: "French",
    },
    Language {
        mc: "de_de",
        tg: "de",
        tg_name: "German",
    },
    Language {
        mc: "ru_ru",
        tg: "ru",
        tg_name: "Russian",
    },
    Language {
        mc: "pt_br",
        tg: "pt",
        tg_name: "Portuguese",
    },
    Language {
        mc: "pt_pt",
        tg: "pt",
        tg_name: "Portuguese",
    },
    Language {
        mc: "it_it",
        tg: "it",
        tg_name: "Italian",
    },
    Language {
        mc: "ar_sa",
        tg: "ar",
        tg_name: "Arabic",
    },
    Language {
        mc: "hi_in",
        tg: "hi",
        tg_name: "Hindi",
    },
    Language {
        mc: "tr_tr",
        tg: "tr",
        tg_name: "Turkish",
    },
    Language {
        mc: "vi_vn",
        tg: "vi",
        tg_name: "Vietnamese",
    },
    Language {
        mc: "th_th",
        tg: "th",
        tg_name: "Thai",
    },
    Language {
        mc: "id_id",
        tg: "id",
        tg_name: "Indonesian",
    },
    Language {
        mc: "pl_pl",
        tg: "pl",
        tg_name: "Polish",
    },
    Language {
        mc: "nl_nl",
        tg: "nl",
        tg_name: "Dutch",
    },
    Language {
        mc: "uk_ua",
        tg: "uk",
        tg_name: "Ukrainian",
    },
    Language {
        mc: "cs_cz",
        tg: "cs",
        tg_name: "Czech",
    },
    Language {
        mc: "sv_se",
        tg: "sv",
        tg_name: "Swedish",
    },
    Language {
        mc: "da_dk",
        tg: "da",
        tg_name: "Danish",
    },
    Language {
        mc: "fi_fi",
        tg: "fi",
        tg_name: "Finnish",
    },
    Language {
        mc: "no_no",
        tg: "nb",
        tg_name: "Norwegian Bokmål",
    },
    Language {
        mc: "el_gr",
        tg: "el",
        tg_name: "Greek",
    },
    Language {
        mc: "he_il",
        tg: "he",
        tg_name: "Hebrew",
    },
    Language {
        mc: "hu_hu",
        tg: "hu",
        tg_name: "Hungarian",
    },
    Language {
        mc: "ro_ro",
        tg: "ro",
        tg_name: "Romanian",
    },
    Language {
        mc: "sk_sk",
        tg: "sk",
        tg_name: "Slovak",
    },
    Language {
        mc: "bg_bg",
        tg: "bg",
        tg_name: "Bulgarian",
    },
    Language {
        mc: "hr_hr",
        tg: "hr",
        tg_name: "Croatian",
    },
    Language {
        mc: "sr_sp",
        tg: "sr",
        tg_name: "Serbian",
    },
    Language {
        mc: "lt_lt",
        tg: "lt",
        tg_name: "Lithuanian",
    },
    Language {
        mc: "lv_lv",
        tg: "lv",
        tg_name: "Latvian",
    },
    Language {
        mc: "et_ee",
        tg: "et",
        tg_name: "Estonian",
    },
    Language {
        mc: "sl_si",
        tg: "sl",
        tg_name: "Slovenian",
    },
    Language {
        mc: "ca_es",
        tg: "ca",
        tg_name: "Catalan",
    },
    Language {
        mc: "eu_es",
        tg: "eu",
        tg_name: "Basque",
    },
    Language {
        mc: "gl_es",
        tg: "gl",
        tg_name: "Galician",
    },
    Language {
        mc: "fa_ir",
        tg: "fa",
        tg_name: "Persian",
    },
    Language {
        mc: "ms_my",
        tg: "ms",
        tg_name: "Malay",
    },
    Language {
        mc: "fil_ph",
        tg: "fil",
        tg_name: "Filipino",
    },
    Language {
        mc: "tl_ph",
        tg: "tl",
        tg_name: "Tagalog",
    },
    Language {
        mc: "af_za",
        tg: "af",
        tg_name: "Afrikaans",
    },
    Language {
        mc: "ast_es",
        tg: "es",
        tg_name: "Spanish",
    },
    Language {
        mc: "az_az",
        tg: "az",
        tg_name: "Azerbaijani",
    },
    Language {
        mc: "ba_ru",
        tg: "ba",
        tg_name: "Bashkir",
    },
    Language {
        mc: "bar",
        tg: "de",
        tg_name: "German",
    },
    Language {
        mc: "be_by",
        tg: "be",
        tg_name: "Belarusian",
    },
    Language {
        mc: "be_latn",
        tg: "be",
        tg_name: "Belarusian",
    },
    Language {
        mc: "br_fr",
        tg: "br",
        tg_name: "Breton",
    },
    Language {
        mc: "brb",
        tg: "nl",
        tg_name: "Dutch",
    },
    Language {
        mc: "bs_ba",
        tg: "bs",
        tg_name: "Bosnian",
    },
    Language {
        mc: "cbk_zam",
        tg: "es",
        tg_name: "Spanish",
    },
    Language {
        mc: "cv_cu",
        tg: "cv",
        tg_name: "Chuvash",
    },
    Language {
        mc: "cy_gb",
        tg: "cy",
        tg_name: "Welsh",
    },
    Language {
        mc: "de_at",
        tg: "de",
        tg_name: "German",
    },
    Language {
        mc: "de_ch",
        tg: "de",
        tg_name: "German",
    },
    Language {
        mc: "en_au",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "en_ca",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "en_gb",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "en_nz",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "en_pt",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "en_ud",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "enp",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "enws",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "eo_uy",
        tg: "eo",
        tg_name: "Esperanto",
    },
    Language {
        mc: "es_ar",
        tg: "es",
        tg_name: "Spanish",
    },
    Language {
        mc: "es_cl",
        tg: "es",
        tg_name: "Spanish",
    },
    Language {
        mc: "es_ec",
        tg: "es",
        tg_name: "Spanish",
    },
    Language {
        mc: "es_mx",
        tg: "es",
        tg_name: "Spanish",
    },
    Language {
        mc: "es_uy",
        tg: "es",
        tg_name: "Spanish",
    },
    Language {
        mc: "es_ve",
        tg: "es",
        tg_name: "Spanish",
    },
    Language {
        mc: "esan",
        tg: "es",
        tg_name: "Spanish",
    },
    Language {
        mc: "fo_fo",
        tg: "fo",
        tg_name: "Faroese",
    },
    Language {
        mc: "fr_ca",
        tg: "fr",
        tg_name: "French",
    },
    Language {
        mc: "fr_ch",
        tg: "fr",
        tg_name: "French",
    },
    Language {
        mc: "fra_de",
        tg: "de",
        tg_name: "German",
    },
    Language {
        mc: "fur_it",
        tg: "it",
        tg_name: "Italian",
    },
    Language {
        mc: "fy_nl",
        tg: "fy",
        tg_name: "Western Frisian",
    },
    Language {
        mc: "ga_ie",
        tg: "ga",
        tg_name: "Irish",
    },
    Language {
        mc: "gd_gb",
        tg: "gd",
        tg_name: "Scottish Gaelic",
    },
    Language {
        mc: "go_fr",
        tg: "fr",
        tg_name: "French",
    },
    Language {
        mc: "got_de",
        tg: "de",
        tg_name: "German",
    },
    Language {
        mc: "hal_ua",
        tg: "uk",
        tg_name: "Ukrainian",
    },
    Language {
        mc: "haw_us",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "hn_no",
        tg: "nb",
        tg_name: "Norwegian Bokmål",
    },
    Language {
        mc: "hy_am",
        tg: "hy",
        tg_name: "Armenian",
    },
    Language {
        mc: "ig_ng",
        tg: "ig",
        tg_name: "Igbo",
    },
    Language {
        mc: "io_en",
        tg: "io",
        tg_name: "Ido",
    },
    Language {
        mc: "is_is",
        tg: "is",
        tg_name: "Icelandic",
    },
    Language {
        mc: "isv",
        tg: "pl",
        tg_name: "Polish",
    },
    Language {
        mc: "jbo_en",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "jv_id",
        tg: "jv",
        tg_name: "Javanese",
    },
    Language {
        mc: "ka_ge",
        tg: "ka",
        tg_name: "Georgian",
    },
    Language {
        mc: "kk_kz",
        tg: "kk",
        tg_name: "Kazakh",
    },
    Language {
        mc: "kn_in",
        tg: "kn",
        tg_name: "Kannada",
    },
    Language {
        mc: "ksh",
        tg: "de",
        tg_name: "German",
    },
    Language {
        mc: "kw_gb",
        tg: "kw",
        tg_name: "Cornish",
    },
    Language {
        mc: "ky_kg",
        tg: "ky",
        tg_name: "Kyrgyz",
    },
    Language {
        mc: "la_la",
        tg: "la",
        tg_name: "Latin",
    },
    Language {
        mc: "lb_lu",
        tg: "lb",
        tg_name: "Luxembourgish",
    },
    Language {
        mc: "li_li",
        tg: "nl",
        tg_name: "Dutch",
    },
    Language {
        mc: "lmo",
        tg: "it",
        tg_name: "Italian",
    },
    Language {
        mc: "lo_la",
        tg: "lo",
        tg_name: "Lao",
    },
    Language {
        mc: "lol_us",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "lzh",
        tg: "zh-Hans",
        tg_name: "Chinese (Simplified)",
    },
    Language {
        mc: "mk_mk",
        tg: "mk",
        tg_name: "Macedonian",
    },
    Language {
        mc: "mn_mn",
        tg: "mn",
        tg_name: "Mongolian",
    },
    Language {
        mc: "mt_mt",
        tg: "mt",
        tg_name: "Maltese",
    },
    Language {
        mc: "nah",
        tg: "es",
        tg_name: "Spanish",
    },
    Language {
        mc: "nds_de",
        tg: "de",
        tg_name: "German",
    },
    Language {
        mc: "nl_be",
        tg: "nl",
        tg_name: "Dutch",
    },
    Language {
        mc: "nn_no",
        tg: "nn",
        tg_name: "Norwegian Nynorsk",
    },
    Language {
        mc: "oc_fr",
        tg: "oc",
        tg_name: "Occitan",
    },
    Language {
        mc: "ovd",
        tg: "sv",
        tg_name: "Swedish",
    },
    Language {
        mc: "pls",
        tg: "es",
        tg_name: "Spanish",
    },
    Language {
        mc: "qcb_es",
        tg: "es",
        tg_name: "Spanish",
    },
    Language {
        mc: "qid",
        tg: "id",
        tg_name: "Indonesian",
    },
    Language {
        mc: "qya_aa",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "rpr",
        tg: "ru",
        tg_name: "Russian",
    },
    Language {
        mc: "ry_ua",
        tg: "uk",
        tg_name: "Ukrainian",
    },
    Language {
        mc: "sah_sah",
        tg: "ru",
        tg_name: "Russian",
    },
    Language {
        mc: "se_no",
        tg: "se",
        tg_name: "Northern Sami",
    },
    Language {
        mc: "so_so",
        tg: "so",
        tg_name: "Somali",
    },
    Language {
        mc: "sq_al",
        tg: "sq",
        tg_name: "Albanian",
    },
    Language {
        mc: "sr_cs",
        tg: "sr",
        tg_name: "Serbian",
    },
    Language {
        mc: "sxu",
        tg: "de",
        tg_name: "German",
    },
    Language {
        mc: "szl",
        tg: "pl",
        tg_name: "Polish",
    },
    Language {
        mc: "ta_in",
        tg: "ta",
        tg_name: "Tamil",
    },
    Language {
        mc: "tlh_aa",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "tok",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "tt_ru",
        tg: "tt",
        tg_name: "Tatar",
    },
    Language {
        mc: "tzo_mx",
        tg: "es",
        tg_name: "Spanish",
    },
    Language {
        mc: "uz_uz",
        tg: "uz",
        tg_name: "Uzbek",
    },
    Language {
        mc: "val_es",
        tg: "ca",
        tg_name: "Catalan",
    },
    Language {
        mc: "vec_it",
        tg: "it",
        tg_name: "Italian",
    },
    Language {
        mc: "vp_vl",
        tg: "en",
        tg_name: "English",
    },
    Language {
        mc: "vro",
        tg: "et",
        tg_name: "Estonian",
    },
    Language {
        mc: "yi_de",
        tg: "yi",
        tg_name: "Yiddish",
    },
    Language {
        mc: "yo_ng",
        tg: "yo",
        tg_name: "Yoruba",
    },
    Language {
        mc: "zlm_arab",
        tg: "ms",
        tg_name: "Malay",
    },
];

pub const MODELS: &[(&str, &str)] = &[
    (
        "translategemma:4b",
        "chat_translate.model.translategemma_4b",
    ),
    (
        "translategemma:12b",
        "chat_translate.model.translategemma_12b",
    ),
    ("aya-expanse:8b", "chat_translate.model.aya_expanse_8b"),
    ("qwen3.5:9b", "chat_translate.model.qwen3_5_9b"),
    ("hy-mt3-1.8b-mc:q8_0", "chat_translate.model.mc_1_8b"),
];

pub const DEFAULT_MODEL: &str = "translategemma:4b";
pub const RECOMMENDED_MODEL: &str = "hy-mt3-1.8b-mc:q8_0";

pub fn by_mc(code: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|language| language.mc == code)
}

pub fn model_id(index: usize) -> &'static str {
    MODELS.get(index).map_or(DEFAULT_MODEL, |model| model.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_minecraft_languages_are_listed_once() {
        assert_eq!(LANGUAGES.len(), 145);
        let mut codes: Vec<_> = LANGUAGES.iter().map(|language| language.mc).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), LANGUAGES.len());
        assert_eq!(LANGUAGES[0].mc, "en_us");
    }

    #[test]
    fn supported_and_joke_languages_map_to_translation_codes() {
        assert_eq!(by_mc("zh_cn").unwrap().tg, "zh-Hans");
        assert_eq!(by_mc("zh_tw").unwrap().tg, "zh-Hant");
        assert_eq!(by_mc("pt_br").unwrap().tg, "pt");
        assert_eq!(by_mc("lol_us").unwrap().tg, "en");
        assert_eq!(by_mc("en_pt").unwrap().tg, "en");
        assert_eq!(by_mc("ast_es").unwrap().tg, "es");
        assert_eq!(by_mc("brb").unwrap().tg, "nl");
        assert_eq!(by_mc("lmo").unwrap().tg, "it");
        assert_eq!(by_mc("unknown").map(|language| language.tg), None);
    }

    #[test]
    fn the_default_model_is_the_first_choice() {
        assert_eq!(MODELS.len(), 5);
        assert_eq!(model_id(0), "translategemma:4b");
        assert_eq!(model_id(MODELS.len() - 1), RECOMMENDED_MODEL);
        assert_eq!(model_id(99), "translategemma:4b");
    }
}
