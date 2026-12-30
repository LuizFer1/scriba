//! O índice, do lado de quem o escreve.

use std::collections::BTreeMap;
use std::io::{Cursor, Write as _};
use std::path::Path;

use jiff::{Timestamp, ToSpan as _};
use scriba_community::catalog::{Catalog, SIGNED_NAME, hash};
use scriba_community::{Manifest, Package, Surroundings};
use scriba_core::update::PublicKey;
use scriba_core::update::sign::{Purpose, SecretKey};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::listing::Blocked;
use crate::{Listing, Listings};

/// A assinatura é de toda semana: três falhas seguidas ainda não vencem.
const DAYS: i64 = 30;

/// As regras que dependem da janela, como os atalhos, quem confere é o próprio
/// `scriba plugin check`, no CI.
const AROUND: Surroundings = Surroundings {
    block_taken: |_| false,
    keys_valid: |_| true,
};

/// Um índice sem data nem assinatura.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Draft {
    /// O do último índice assinado.
    number: u64,
    plugins: Vec<Entry>,
    #[serde(default)]
    blocked: Vec<Blocked>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    /// Como veio no pacote, com os campos que esta versão não conhece.
    manifest: Value,
    package: Asset,
    #[serde(skip_serializing_if = "Option::is_none")]
    readme: Option<Asset>,
    /// De onde foi compilado. O aplicativo não lê.
    source: Listing,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Asset {
    size: usize,
    sha256: String,
}

/// O próximo plugin a compilar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Next {
    pub id: String,
    pub source: Listing,
    /// O endereço do que há para revisar.
    pub review: String,
    /// O que a versão publicada pede, se há uma.
    pub permissions: Option<String>,
    /// Se há outros à espera depois deste.
    pub more: bool,
}

impl Draft {
    /// O índice publicado, de onde se continua.
    pub fn published(signed: &[u8], key: &PublicKey) -> Result<Self, String> {
        Catalog::read(signed, key, AROUND).map_err(|error| format!("{error:?}"))?;
        let text = signed.splitn(2, |byte| *byte == b'\n').nth(1);
        serde_json::from_slice(text.unwrap_or_default()).map_err(|error| error.to_string())
    }

    pub fn next(&self, listings: &Listings) -> Option<Next> {
        let mut waiting = listings
            .plugins
            .iter()
            .filter(|(id, listing)| self.entry(id).is_none_or(|entry| entry.source != **listing));
        let (id, source) = waiting.next()?;
        let before = self.entry(id);
        Some(Next {
            id: id.clone(),
            source: source.clone(),
            review: source.review(before.map(|entry| &entry.source)),
            permissions: before.map(Entry::permissions),
            more: waiting.next().is_some(),
        })
    }

    /// Junta o plugin compilado, se há um, tira os que saíram da lista e grava em
    /// `out` os arquivos novos. `built` diz qual foi compilado e em que pasta
    /// está: o id do manifesto, sozinho, seria a palavra de quem o escreveu.
    pub fn update(
        mut self,
        listings: &Listings,
        built: Option<(&str, &Path)>,
        out: &Path,
    ) -> Result<Self, String> {
        if let Some((id, folder)) = built {
            let entry = self.pack(listings, id, folder, out)?;
            self.plugins.retain(|old| old.id() != entry.id());
            self.plugins.push(entry);
        }
        self.plugins
            .retain(|entry| listings.plugins.contains_key(entry.id()));
        self.blocked.clone_from(&listings.blocked);
        Ok(self)
    }

    fn pack(
        &self,
        listings: &Listings,
        asked: &str,
        built: &Path,
        out: &Path,
    ) -> Result<Entry, String> {
        let package = Package::from_folder(built, AROUND).map_err(|error| format!("{error:?}"))?;
        let Manifest {
            id,
            version,
            repository,
            ..
        } = &package.manifest;
        if id != asked {
            return Err(format!("{asked}: o manifesto diz que o plugin é {id}"));
        }
        let source = listings.plugins.get(id);
        let source = source.ok_or_else(|| format!("{id} não está na lista"))?;
        if source.repository != *repository {
            return Err(format!(
                "{id}: o manifesto diz que o código é de {repository}"
            ));
        }
        let old = self.entry(id).and_then(Entry::version);
        if old.is_some_and(|old| *version <= old) {
            return Err(format!(
                "{id}: a versão {version} não é maior que a publicada"
            ));
        }
        let failed = |error: &dyn std::fmt::Display| format!("{id}: {error}");
        let manifest = std::fs::read(built.join("manifest.json")).map_err(|e| failed(&e))?;
        let zip = zipped(&manifest, &package).map_err(|error| failed(&error))?;
        let write = |kind: &str, content: &[u8]| {
            std::fs::write(out.join(format!("{id}-{version}.{kind}")), content)
                .map(|()| Asset::of(content))
                .map_err(|error| failed(&error))
        };
        let readme = package.readme.as_ref();
        Ok(Entry {
            manifest: serde_json::from_slice(&manifest).map_err(|error| failed(&error))?,
            package: write("zip", &zip)?,
            readme: readme
                .map(|text| write("md", text.as_bytes()))
                .transpose()?,
            source: source.clone(),
        })
    }

    fn entry(&self, id: &str) -> Option<&Entry> {
        self.plugins.iter().find(|entry| entry.id() == id)
    }
}

impl Entry {
    fn id(&self) -> &str {
        self.manifest["id"].as_str().unwrap_or_default()
    }

    fn version(&self) -> Option<semver::Version> {
        self.manifest["version"].as_str()?.parse().ok()
    }

    fn permissions(&self) -> String {
        let asked = self.manifest["permissions"].as_array();
        let asked = asked.into_iter().flatten().filter_map(Value::as_str);
        asked.collect::<Vec<_>>().join(", ")
    }
}

impl Asset {
    fn of(content: &[u8]) -> Self {
        Self {
            size: content.len(),
            sha256: hash(content),
        }
    }
}

/// O conteúdo de `index.signed`, conferido como o aplicativo o confere: um
/// plugin que ele não mostraria, ou um bloqueio que ele não entende, não sai.
pub fn sign(draft: &Draft, key: &SecretKey, now: Timestamp) -> Result<String, String> {
    #[derive(Serialize)]
    struct Written<'a> {
        number: u64,
        expires: String,
        plugins: &'a [Entry],
        blocked: &'a [Blocked],
    }
    let clock = u64::try_from(now.as_second()).unwrap_or_default();
    let written = Written {
        // Só cresce, mesmo que o relógio volte.
        number: clock.max(draft.number + 1),
        expires: (now + (24 * DAYS).hours()).to_string(),
        plugins: &draft.plugins,
        blocked: &draft.blocked,
    };
    let text = serde_json::to_string(&written).map_err(|error| error.to_string())?;
    let signature = key
        .sign_as(Purpose::Catalog, SIGNED_NAME, text.as_bytes())
        .map_err(|error| error.to_string())?;
    let signed = format!("{signature}{text}");
    let seen = Catalog::read(signed.as_bytes(), &key.public(), AROUND);
    let seen = seen.map_err(|error| format!("{error:?}"))?;
    let ids: BTreeMap<_, _> = draft.plugins.iter().map(|it| (it.id(), it)).collect();
    if ids.len() != draft.plugins.len() || !ids.keys().all(|id| seen.plugins.contains_key(*id)) {
        return Err("o aplicativo não leria todos os plugins deste índice".into());
    }
    Ok(signed)
}

fn zipped(manifest: &[u8], package: &Package) -> zip::result::ZipResult<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let readme = package.readme.as_ref().map(String::as_bytes);
    let files = [
        ("manifest.json", Some(manifest)),
        ("plugin.wasm", Some(package.wasm.as_slice())),
        ("README.md", readme),
    ];
    for (name, content) in files {
        if let Some(content) = content {
            zip.start_file(name, SimpleFileOptions::default())?;
            zip.write_all(content)?;
        }
    }
    Ok(zip.finish()?.into_inner())
}
