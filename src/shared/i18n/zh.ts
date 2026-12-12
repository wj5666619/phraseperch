/// 中文基准词表（key 扁平；英文缺失时回退到本表）。
export const zhDict: Record<string, string> = {
  "app.name": "纳言",
  "app.subtitle": "PhrasePerch",

  "common.searchPlaceholder": "搜索历史内容…",
  "common.emoji": "表情库",
  "common.settings": "设置",
  "common.clear": "清除",
  "common.choose": "选择",
  "common.systemDefault": "跟随系统默认应用",

  "view.all": "全部",
  "view.favorites": "收藏",
  "view.tags": "标签",

  "filter.type.all": "全部",
  "filter.type.text": "文字",
  "filter.type.image": "图片",
  "filter.type.file": "文件",
  "filter.type.link": "URL",
  "filter.type.code": "代码",
  "filter.type.video": "视频",
  "filter.type.richText": "带格式",

  "filter.time.all": "全部时间",
  "filter.time.today": "今天",
  "filter.time.yesterday": "昨天",
  "filter.time.7d": "近 7 天",
  "filter.time.30d": "近 30 天",
  "filter.time.title": "按时间筛选",
  "filter.source.all": "全部来源",
  "filter.source.title": "按来源应用筛选",

  "settings.language": "语言",
  "settings.group.general": "常规设置",
  "settings.group.about": "关于与更新",
  "settings.group.openApp": "默认打开程序",

  // 通用动作
  "action.copy": "复制",
  "action.copyPlain": "纯文本",
  "action.pin": "置顶",
  "action.unpin": "取消置顶",
  "action.favorite": "收藏",
  "action.unfavorite": "取消收藏",
  "action.delete": "删除",
  "action.externalOpen": "外部打开",
  "action.addQueue": "加入队列",
  "action.removeQueue": "移出队列",
  "action.pinUp": "置顶上移",
  "action.pinDown": "置顶下移",
  "action.cancel": "取消",
  "action.confirm": "确认",
  "action.add": "添加",
  "action.addPolicy": "新增策略",
  "action.chooseImage": "选择图片",

  // 视图状态
  "state.loading": "加载中…",
  "state.emptyMatch": "暂无匹配的剪贴内容",
  "state.emptyDetail": "选择一条记录查看详情",
  "state.emptyTags": "还没有标签，给条目打上标签吧",
  "state.queue": "粘贴队列",
  "state.pasteInOrder": "按顺序粘贴",
  "state.backToTop": "回到顶部",
  "state.hiddenSensitive": "已隐藏敏感内容",
  "state.reveal": "显示",
  "state.hide": "隐藏",
  "state.toggleRevealOn": "显示敏感内容",
  "state.toggleRevealOff": "隐藏敏感内容",
  "state.queueTipAdded": "已在粘贴队列",
  "state.queueTipAdd": "加入粘贴队列",
  "state.imgAlt": "剪贴图片",
  "state.colorTitle": "选择标签颜色",
  "state.colorDefault": "默认",

  // Toast
  "toast.copied": "已复制到剪贴板",
  "toast.copiedPlain": "已以纯文本复制",
  "toast.pastedCount": "已按顺序粘贴 {n} 条到前台应用",
  "toast.queueEmpty": "队列为空",

  // 对话框
  "confirm.deleteTitle": "删除这条记录？",
  "confirm.clearQueueTitle": "清空粘贴队列？",
  "confirm.clearQueueMsg": "队列中有 {n} 条记录",

  // 详情
  "detail.addTagPlaceholder": "添加标签…",
  "detail.note": "备注",
  "detail.notePlaceholder": "写点备注…",
  "detail.plainTitle": "仅复制纯文本内容",
  "detail.externalTitle": "用系统默认应用打开（文本编辑保存后自动回写）",

  // 抽屉
  "drawer.settings": "设置",
  "drawer.tags": "标签管理",
  "drawer.emoji": "表情库",

  // 表情
  "emoji.searchPlaceholder": "搜索表情…",
  "emoji.favorites": "收藏",
  "emoji.insertTip": "点击插入/复制",
  "emoji.favorited": "已收藏",
  "emoji.group.face": "表情",
  "emoji.group.gesture": "手势",
  "emoji.group.heart": "爱心",
  "emoji.group.symbol": "符号",
  "emoji.group.animal": "动物",
  "emoji.group.food": "食物",
};
