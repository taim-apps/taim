use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativePluginDeclarativeUiSchema {
    #[serde(default)]
    pub translations: HashMap<String, HashMap<String, String>>,
    #[serde(default = "default_declarative_ui_component_version")]
    pub component_version: u8,
    #[serde(default = "default_declarative_ui_kind")]
    pub kind: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub sections: Vec<NativePluginDeclarativeUiSection>,
    #[serde(default)]
    pub controls: Vec<NativePluginDeclarativeUiControl>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativePluginDeclarativeUiSection {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub controls: Vec<NativePluginDeclarativeUiControl>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativePluginDeclarativeUiControl {
    pub kind: String,
    /// Interpreted only by the discovery form contract.
    #[serde(default, rename = "use", skip_serializing_if = "Option::is_none")]
    pub discovery_use: Option<String>,
    /// Non-secret configuration fields that determine which identity may use this secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_scope: Option<Vec<String>>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub placeholder: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    /// Hover hint for static readouts; the host renders the tooltip chrome.
    #[serde(default)]
    pub tooltip: Option<String>,
    #[serde(default)]
    pub variant: Option<String>,
    #[serde(default)]
    pub tone: Option<String>,
    #[serde(default)]
    pub size: Option<String>,
    #[serde(default)]
    pub gap: Option<String>,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub options: Option<Vec<NativePluginDeclarativeUiOption>>,
    #[serde(default)]
    pub rows: Option<Vec<Value>>,
    #[serde(default)]
    pub row_key: Option<String>,
    #[serde(default)]
    pub selectable: bool,
    #[serde(default)]
    pub columns: Option<Vec<String>>,
    #[serde(default)]
    pub column_defs: Option<Vec<NativePluginDeclarativeUiColumn>>,
    #[serde(default)]
    pub children: Vec<NativePluginDeclarativeUiControl>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub indeterminate: bool,
    #[serde(default)]
    pub strong: bool,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub loading: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativePluginDeclarativeUiOption {
    pub label: String,
    pub value: Value,
}

/// Describes one host-rendered table column without exposing layout code.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativePluginDeclarativeUiColumn {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub style: Option<String>,
}


fn default_declarative_ui_kind() -> String {
    "form".to_string()
}

fn default_declarative_ui_component_version() -> u8 {
    1
}
