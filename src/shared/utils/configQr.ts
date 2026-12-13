// 局域网配对二维码：把本机地址与配对令牌编码为二维码文本。
// 独立重写，前缀与字段均为本项目自有；扫码导入解析后置。

export interface LanQrPayload {
  v: 1;
  type: "phraseperch-lan";
  lan: {
    host: string;
    port: number;
    token: string;
  };
}

export function buildLanQr(input: {
  host: string;
  port: number;
  token: string;
}): LanQrPayload {
  return {
    v: 1,
    type: "phraseperch-lan",
    lan: {
      host: input.host.trim(),
      port: input.port,
      token: input.token,
    },
  };
}

export function lanQrReady(payload: LanQrPayload): boolean {
  return payload.lan.host.length > 0 && payload.lan.token.length > 0;
}

export function qrText(payload: LanQrPayload): string {
  return JSON.stringify(payload);
}
