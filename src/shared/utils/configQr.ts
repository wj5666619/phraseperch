// 配置分享二维码：把 WebDAV / MQTT 连接配置编码为二维码文本。
// 独立重写，前缀与字段均为本项目自有；扫码导入解析后置。

export interface WebdavQrPayload {
  v: 1;
  type: "phraseperch-webdav";
  webdav: {
    url: string;
    username: string;
    password: string;
    dir: string;
  };
}

export interface MqttQrPayload {
  v: 1;
  type: "phraseperch-mqtt";
  mqtt: {
    server: string;
    port: number;
    protocol: string;
    username: string;
    password: string;
    topic: string;
  };
}

export function buildWebdavQr(input: {
  url: string;
  username: string;
  password: string;
  dir: string;
}): WebdavQrPayload {
  return {
    v: 1,
    type: "phraseperch-webdav",
    webdav: {
      url: input.url.trim(),
      username: input.username.trim(),
      password: input.password,
      dir: input.dir.trim() || "phraseperch-sync",
    },
  };
}

export function buildMqttQr(input: {
  server: string;
  port: number;
  protocol: string;
  username: string;
  password: string;
  topic: string;
}): MqttQrPayload {
  return {
    v: 1,
    type: "phraseperch-mqtt",
    mqtt: {
      server: input.server.trim(),
      port: input.port,
      protocol: input.protocol.trim() || "wss://",
      username: input.username.trim(),
      password: input.password,
      topic: input.topic.trim(),
    },
  };
}

export function webdavQrReady(payload: WebdavQrPayload): boolean {
  return payload.webdav.url.length > 0;
}

export function mqttQrReady(payload: MqttQrPayload): boolean {
  return payload.mqtt.server.length > 0 && payload.mqtt.topic.length > 0;
}

export function qrText(payload: WebdavQrPayload | MqttQrPayload): string {
  return JSON.stringify(payload);
}
