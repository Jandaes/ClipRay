import type { TranslationKeys } from "./en";

const zh: TranslationKeys = {
  panel: {
    searchPlaceholder: "搜索剪贴板历史...",
    noResults: "没有找到结果",
    emptyState: "复制一些内容开始使用",
    clipCount: "{{count}} 条记录",
    clearAll: "清空全部",
    loading: "加载中...",
  },
  actions: {
    paste: "粘贴",
    pin: "置顶",
    unpin: "取消置顶",
    delete: "删除",
    snippet: "模板",
    saveSnippet: "保存为模板",
  },
  footer: {
    navigate: "导航",
    pasteAction: "粘贴",
    close: "关闭",
  },
  clipTypes: {
    text: "文本",
    code: "代码",
    link: "链接",
    file: "文件",
    image: "图片",
  },
  tray: {
    show: "显示 ClipRay",
    quit: "退出",
  },
  settings: {
    title: "设置",
    language: "语言",
    theme: "主题",
    themeLight: "浅色",
    themeDark: "深色",
    themeSystem: "跟随系统",
    historyLimit: "历史记录上限",
    autoStart: "开机自启",
    shortcut: "快捷键",
    pressKeys: "按下快捷键...",
    close: "关闭",
    about: "关于 ClipRay",
    version: "版本",
  },
  snippets: {
    title: "代码模板",
    manage: "管理",
    search: "搜索模板...",
    empty: "暂无模板",
    namePlaceholder: "模板名称",
    language: "语言",
    tagsPlaceholder: "标签（逗号分隔）",
    contentPlaceholder: "内容（使用 {{变量名}} 作为占位符）",
    save: "保存",
    update: "更新",
    cancel: "取消",
    namePrompt: "输入模板名称：",
    variable: "变量",
  },
};

export default zh;
