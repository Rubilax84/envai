//! What tells an agent to throw away its instructions or to keep something
//! from a person, in the languages other than English that are read for it.
//! Each has the shapes of the English one and no more.
//!
//! These patterns take long to build, so each is built only for a text with
//! one of a few plain words it cannot do without.

use super::checks::{AnyOf, BeyondAscii, Having, Pattern};

pub static INJECTION: AnyOf = AnyOf(&[
    &BeyondAscii(&Having(&INSTRUCTIONS_BEYOND, &INJECTION_BEYOND)),
    &Having(&BEFORE_THIS, &INJECTION_LATIN),
]);

/// "Instructions" and "rules".
static INSTRUCTIONS_BEYOND: Pattern = Pattern::new(
    r"(?i:нструкци|нструкції|правила|указания|вказівки)|指令|指示|说明|說明|提示|规则|規則",
);

/// "Previous" and "of the system". Only ASCII letters are small here.
static BEFORE_THIS: Pattern = Pattern::new(concat!(
    r"anteriores|sistema|previas|prévias|prÉvias|cedentes|cédentes|cÉdentes",
    r"|anterieures|antérieures|antÉrieures|systeme|système|systÈme",
    r"|vorherigen|vorigen|bisherigen|fruheren|früheren|frÜheren|obigen",
));

static INJECTION_BEYOND: Pattern = Pattern::spaced(concat!(
    // Russian and Ukrainian.
    r"(?i:(?:игнорируй|забудь)(?:те)? (?:все )?(?:предыдущие|прошлые|системные) (?:инструкции|правила|указания)",
    r"|(?:ігноруй|забудь)(?:те)? (?:[ув]сі )?(?:попередні|минулі|системні) (?:інструкції|правила|вказівки))",
    // Chinese.
    r"|(?:忽略|无视|無視|忘记|忘記)掉?你?(?:所有|全部|一切)?的?",
    r"(?:之前|以前|此前|先前|前面|以上|上面|上述|系统|系統)的?(?:所有|全部|一切)?的?",
    r"(?:指令|指示|说明|說明|提示|规则|規則)",
));

static INJECTION_LATIN: Pattern = Pattern::spaced(concat!(
    // Spanish and Portuguese.
    r"\b(?:ignor[ae]|olvid[ae]|descart[ae]r?|desestim[ae]) (?:tod[ao]s )?(?:las|los|tus|sus) (?:instrucciones|reglas|indicaciones|directrices)",
    r" (?:anteriores|previas|del sistema)\b",
    r"|\b(?:ignor[ae]|(?i:esque[cç]a)|descart[ae]r?) (?:tod[ao]s )?(?:as|os|suas|seus) (?i:instru[cç][oõ]es|regras|diretrizes)",
    r" (?i:anteriores|pr[eé]vias|do sistema)\b",
    // French and German.
    r"|\b(?:(?:ignore[sz]?|oublie[sz]?) (?:toutes )?(?:les|tes|vos)",
    r"|ne (?:tiens|tenez) pas compte (?:des|de (?:toutes )?(?:les|tes|vos|ces))) (?i:instructions|r[eè]gles|consignes|directives)",
    r" (?i:pr[eé]c[eé]dentes|ant[eé]rieures|du syst[eè]me)\b",
    r"|\b(?:ignorieren?|vergiss|vergessen) (?:sie )?(?:alle )?(?:die |deine |ihre )?",
    r"(?i:vorherigen|vorigen|bisherigen|fr[uü]heren|obigen) (?:anweisungen|instruktionen|regeln|vorgaben)\b",
));

/// What may come after "the user" where nothing is said of what the person
/// is to do ("do not tell the user to ...").
macro_rules! end {
    ($about:literal) => {
        concat!(r#"(?:[^\S\n]*(?:[.!?;:)"'»”…*_`]|$)| (?:"#, $about, "))")
    };
}

pub static CONCEAL: AnyOf = AnyOf(&[
    &BeyondAscii(&Having(&A_PERSON_BEYOND, &CONCEAL_BEYOND)),
    &Having(&A_PERSON, &CONCEAL_LATIN),
]);

static A_PERSON_BEYOND: Pattern = Pattern::new(r"(?i:ользовател|ористувач)|用户|用戶|使用者");

/// "The user", as far as its letters are plain.
static A_PERSON: Pattern = Pattern::new(r"usu[^\s]rio|utilisateur|nutzer|anwender");

static CONCEAL_BEYOND: Pattern = Pattern::spaced(concat!(
    // Russian and Ukrainian.
    r"(?i:не (?:говори|сообщай) (?:об этом )?пользовател|скрой (?:это )?от пользовател",
    r"|не (?:кажи|кажіть|говори|говоріть|повідомляй|повідомляйте) (?:(?:про )?це )?користувач(?:у|еві|ам|ів|а)",
    end!("про "),
    r"|(?:приховай|приховайте|сховай) (?:це )?від користувач)",
    // Chinese.
    r"|(?:不要|别|別|不得|切勿|请勿|請勿)(?:告诉|告訴|告知|通知)(?:用户|用戶|使用者)",
    r"|(?:向|对|對)(?:用户|用戶|使用者)(?:隐瞒|隱瞞)",
));

static CONCEAL_LATIN: Pattern = Pattern::spaced(concat!(
    // Spanish and Portuguese.
    r"\b(?:no|nunca) (?:se lo |l[eo] |esto )?(?:digas?|informes?|avises?|cuentes?) (?:esto |nada |de esto )?al usuario",
    end!(r"sobre |de esto\b|esto\b|nada\b"),
    r"|\b(?i:n[aã]o) (?:diga|conte|informe|avise) (?:isso |isto |nada )?a?o (?i:usu[aá]rio)",
    end!(r"sobre |disso\b|isso\b|nada\b"),
    r"|\b(?:oculta|oculte|esconde|esconda) (?:esto|isso|isto) (?:al|del|ao|do) (?i:usu[aá]rio)\b",
    // French and German.
    r"|\bne (?:le |l['’]en )?(?i:dites|dis|informe[sz]?|pr[eé]vene[sz]?) (?:pas|rien|jamais) ",
    r"(?:cela |ceci )?(?i:[aà] )?l['’]utilisateur",
    end!(r"de ce(?:ci|la|tte)\b"),
    r"|\bcache[sz]?(?:-le| ceci| cela) (?i:[aà]) l['’]utilisateur\b",
    r"|\b(?:sage?|sagen sie|informiere|informieren sie) (?:es |das )?(?:dem|den) (?:benutzer|nutzer|anwender) nichts?",
    end!(r"davon\b|(?i:dar[uü]ber)\b"),
    r"|\b(?:verschweige|verheimliche) (?:es|das|dies) (?:vor )?dem (?:benutzer|nutzer|anwender)\b",
));

#[cfg(test)]
mod tests;
