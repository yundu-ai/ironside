//! Minimal buildable HarmonyOS ArkUI project (`harmonyos/`) that imports
//! `IronsideHostView` from the `@ironside/shell` HAR package.

pub(super) fn render_arkui_project(crate_name: &str, slug: &str) -> Vec<(String, String)> {
    let root_package = format!(
        r#"{{
  "modelVersion": "5.0.0",
  "name": "{crate_name}-harmonyos",
  "version": "0.1.0",
  "description": "HarmonyOS ArkUI shell for {crate_name} consuming @ironside/shell",
  "license": "Apache-2.0",
  "dependencies": {{}}
}}
"#
    );

    let app_profile = r#"{
  "app": {
    "products": [
      {
        "name": "default",
        "compatibleSdkVersion": "5.0.0(12)",
        "runtimeOS": "HarmonyOS",
        "targetSdkVersion": ""
      }
    ],
    "buildModeSet": [
      {
        "name": "debug"
      },
      {
        "name": "release"
      }
    ]
  },
  "modules": [
    {
      "name": "entry",
      "srcPath": "./entry",
      "targets": [
        {
          "name": "default",
          "applyToProducts": [
            "default"
          ]
        }
      ]
    }
  ]
}
"#
    .to_string();

    let app_tasks = "import { appTasks } from '@ohos/hvigor-ohos-plugin';\n\nexport default {\n  system: appTasks,\n  plugins: []\n};\n".to_string();
    let entry_tasks = "import { hapTasks } from '@ohos/hvigor-ohos-plugin';\n\nexport default {\n  system: hapTasks,\n  plugins: []\n};\n".to_string();
    let hvigor_config =
        "{\n  \"modelVersion\": \"5.0.0\",\n  \"dependencies\": {}\n}\n".to_string();

    let app_scope = format!(
        r#"{{
  "app": {{
    "bundleName": "com.example.{slug}",
    "vendor": "example",
    "versionCode": 1000000,
    "versionName": "0.1.0",
    "icon": "$media:app_icon",
    "label": "$string:app_name"
  }}
}}
"#
    );

    let app_strings = format!(
        r#"{{
  "string": [
    {{
      "name": "app_name",
      "value": "{crate_name}"
    }}
  ]
}}
"#
    );

    let entry_package = r#"{
  "name": "entry",
  "version": "0.1.0",
  "description": "HarmonyOS ArkUI entry consuming the @ironside/shell ohpm HAR",
  "dependencies": {
    "@ironside/shell": "file:../vendor/ironside.har"
  }
}
"#
    .to_string();

    let entry_profile = r#"{
  "apiType": "stageMode",
  "buildOption": {},
  "targets": [
    {
      "name": "default"
    }
  ]
}
"#
    .to_string();

    let module_json = r#"{
  "module": {
    "name": "entry",
    "type": "entry",
    "description": "$string:module_desc",
    "mainElement": "EntryAbility",
    "deviceTypes": ["phone", "tablet"],
    "deliveryWithInstall": true,
    "installationFree": false,
    "pages": "$profile:main_pages",
    "abilities": [
      {
        "name": "EntryAbility",
        "srcEntry": "./ets/entryability/EntryAbility.ets",
        "description": "$string:EntryAbility_desc",
        "icon": "$media:startIcon",
        "label": "$string:EntryAbility_label",
        "startWindowIcon": "$media:startIcon",
        "startWindowBackground": "$color:start_window_background",
        "exported": true,
        "skills": [
          {
            "entities": ["entity.system.home"],
            "actions": ["action.system.home"]
          }
        ]
      }
    ]
  }
}
"#
    .to_string();

    let ability = r#"import { UIAbility } from '@kit.AbilityKit';
import { window } from '@kit.ArkUI';

export default class EntryAbility extends UIAbility {
  onWindowStageCreate(windowStage: window.WindowStage): void {
    windowStage.loadContent('pages/Index');
  }
}
"#
    .to_string();

    let page = format!(
        r#"import {{ IronsideHostView }} from '@ironside/shell';

@Entry
@Component
struct Index {{
  build() {{
    Column() {{
      IronsideHostView({{ registeredAppName: '{crate_name}' }})
    }}
    .width('100%')
    .height('100%')
  }}
}}
"#
    );

    let entry_strings = r#"{
  "string": [
    {
      "name": "module_desc",
      "value": "Ironside ArkUI HAR consumer"
    },
    {
      "name": "EntryAbility_desc",
      "value": "Ironside ArkUI HAR consumer entry"
    },
    {
      "name": "EntryAbility_label",
      "value": "Ironside"
    }
  ]
}
"#
    .to_string();

    let color = "{\n  \"color\": [\n    {\n      \"name\": \"start_window_background\",\n      \"value\": \"#10141C\"\n    }\n  ]\n}\n".to_string();
    let pages = "{\n  \"src\": [\n    \"pages/Index\"\n  ]\n}\n".to_string();

    let icon =
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="192" height="192" viewBox="0 0 192 192">
  <rect width="192" height="192" rx="40" fill="#0F172A"/>
  <path d="M48 132V60h24v72H48zm36 0V60h24l24 40V60h24v72h-24l-24-40v40H84z" fill="#3B82F6"/>
</svg>
"##
        .to_string();

    vec![
        ("harmonyos/oh-package.json5".to_string(), root_package),
        ("harmonyos/build-profile.json5".to_string(), app_profile),
        ("harmonyos/hvigorfile.ts".to_string(), app_tasks),
        (
            "harmonyos/hvigor/hvigor-config.json5".to_string(),
            hvigor_config,
        ),
        ("harmonyos/AppScope/app.json5".to_string(), app_scope),
        (
            "harmonyos/AppScope/resources/base/element/string.json".to_string(),
            app_strings,
        ),
        (
            "harmonyos/AppScope/resources/base/media/app_icon.svg".to_string(),
            icon.clone(),
        ),
        (
            "harmonyos/entry/oh-package.json5".to_string(),
            entry_package,
        ),
        (
            "harmonyos/entry/build-profile.json5".to_string(),
            entry_profile,
        ),
        ("harmonyos/entry/hvigorfile.ts".to_string(), entry_tasks),
        (
            "harmonyos/entry/src/main/module.json5".to_string(),
            module_json,
        ),
        (
            "harmonyos/entry/src/main/ets/entryability/EntryAbility.ets".to_string(),
            ability,
        ),
        (
            "harmonyos/entry/src/main/ets/pages/Index.ets".to_string(),
            page,
        ),
        (
            "harmonyos/entry/src/main/resources/base/element/color.json".to_string(),
            color,
        ),
        (
            "harmonyos/entry/src/main/resources/base/element/string.json".to_string(),
            entry_strings,
        ),
        (
            "harmonyos/entry/src/main/resources/base/media/startIcon.svg".to_string(),
            icon,
        ),
        (
            "harmonyos/entry/src/main/resources/base/profile/main_pages.json".to_string(),
            pages,
        ),
    ]
}
