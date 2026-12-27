// @ts-nocheck
/**
 * 桌宠 bridge 协议：Rune 进程经 stdout 发出的一次请求与宿主应答形状。
 *
 * 管道两端（宿主与 Rune 桌宠进程）各按本文件对齐消息格式。
 * 必须始终成立：URL 已含路由前缀，宿主侧不得再拼一次。
 * @module oc-pet/src/host/helper/bridge
 */

/** 协议行前缀：stdout/stdin 里以此开头的整行 JSON 属于 bridge 协议，其余为日志。 */
export const BRIDGE_PREFIX = 'dsh-pet-bridge:';

/** 桌宠进程的一次请求：URL 是 /dsh-pet-7340/... 路径 + 查询串；
 *  cb = 桌宠本地回调服务器地址（宿主把应答 POST 回去） */
export interface BridgeRequest {
  id: number;
  method: string;
  url: string;
  body?: string;
  cb?: string;
}

/** 宿主对一次请求的应答：json/text 走 body；素材走 file（文件绝对路径，桌宠自行读盘）。 */
export interface BridgeResponse {
  id: number;
  status: number;
  contentType?: string;
  body?: string;
  file?: string;
}

/** bridge 请求处理器（宿主半侧与 handlePetRoute 对接）。 */
export type BridgeHandler = (req: BridgeRequest) => Promise<BridgeResponse>;
