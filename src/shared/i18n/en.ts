/// 英文词表；缺失 key 运行时回退到 zh 基准。
export const enDict: Record<string, string> = {
  "app.name": "PhrasePerch",
  "app.subtitle": "纳言",

  "common.searchPlaceholder": "Search history…",
  "common.emoji": "Emoji",
  "common.settings": "Settings",
  "common.clear": "Clear",
  "common.choose": "Choose",
  "common.systemDefault": "Use system default app",

  "view.all": "All",
  "view.favorites": "Favorites",
  "view.tags": "Tags",

  "filter.type.all": "All",
  "filter.type.text": "Text",
  "filter.type.image": "Image",
  "filter.type.file": "File",
  "filter.type.link": "URL",
  "filter.type.code": "Code",
  "filter.type.video": "Video",
  "filter.type.richText": "Rich text",

  "filter.time.all": "All time",
  "filter.time.today": "Today",
  "filter.time.yesterday": "Yesterday",
  "filter.time.7d": "Last 7 days",
  "filter.time.30d": "Last 30 days",
  "filter.time.title": "Filter by time",
  "filter.source.all": "All sources",
  "filter.source.title": "Filter by source app",

  "settings.language": "Language",
  "settings.group.general": "General",
  "settings.group.about": "About & updates",
  "settings.group.openApp": "Default app",

  // Actions
  "action.copy": "Copy",
  "action.copyPlain": "Plain text",
  "action.pin": "Pin",
  "action.unpin": "Unpin",
  "action.favorite": "Favorite",
  "action.unfavorite": "Unfavorite",
  "action.delete": "Delete",
  "action.externalOpen": "Open externally",
  "action.addQueue": "Add to queue",
  "action.removeQueue": "Remove from queue",
  "action.pinUp": "Move up",
  "action.pinDown": "Move down",
  "action.cancel": "Cancel",
  "action.confirm": "Confirm",
  "action.add": "Add",
  "action.addPolicy": "New policy",
  "action.chooseImage": "Choose image",

  // States
  "state.loading": "Loading…",
  "state.emptyMatch": "No matching clips",
  "state.emptyDetail": "Select a clip to view details",
  "state.emptyTags": "No tags yet — tag a clip to start",
  "state.queue": "Paste queue",
  "state.pasteInOrder": "Paste in order",
  "state.backToTop": "Back to top",
  "state.hiddenSensitive": "Sensitive content hidden",
  "state.reveal": "Show",
  "state.hide": "Hide",
  "state.toggleRevealOn": "Reveal sensitive content",
  "state.toggleRevealOff": "Hide sensitive content",
  "state.queueTipAdded": "In paste queue",
  "state.queueTipAdd": "Add to paste queue",
  "state.imgAlt": "Clipboard image",
  "state.colorTitle": "Choose tag color",
  "state.colorDefault": "Default",

  // Toast
  "toast.copied": "Copied to clipboard",
  "toast.copiedPlain": "Copied as plain text",
  "toast.pastedCount": "Pasted {n} items in order",
  "toast.queueEmpty": "Queue is empty",

  // Confirm dialog
  "confirm.deleteTitle": "Delete this clip?",
  "confirm.clearQueueTitle": "Clear the paste queue?",
  "confirm.clearQueueMsg": "{n} items in the queue",

  // Detail
  "detail.addTagPlaceholder": "Add tag…",
  "detail.note": "Note",
  "detail.notePlaceholder": "Add a note…",
  "detail.plainTitle": "Copy plain text only",
  "detail.externalTitle": "Open with the default app (saved edits write back automatically)",

  // Drawer
  "drawer.settings": "Settings",
  "drawer.tags": "Tags",
  "drawer.emoji": "Emoji",

  // Emoji
  "emoji.searchPlaceholder": "Search emoji…",
  "emoji.favorites": "Favorites",
  "emoji.insertTip": "Click to insert/copy",
  "emoji.favorited": "Favorited",
  "emoji.group.face": "Faces",
  "emoji.group.gesture": "Gestures",
  "emoji.group.heart": "Hearts",
  "emoji.group.symbol": "Symbols",
  "emoji.group.animal": "Animals",
  "emoji.group.food": "Food",
};
