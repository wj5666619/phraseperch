import { Component, type ErrorInfo, type ReactNode } from "react";
import { AlertTriangle, RotateCcw } from "lucide-react";

interface Props {
  children: ReactNode;
}

interface State {
  hasError: boolean;
  message: string;
  stack: string;
}

/**
 * 顶层错误边界：任一子树渲染抛错时兜底显示中性面板，
 * 避免整块窗口透明发黑（此前设置面板偶发黑屏的根因之一即无边界兜底）。
 */
export default class ErrorBoundary extends Component<Props, State> {
  state: State = { hasError: false, message: "", stack: "" };

  static getDerivedStateFromError(error: unknown): State {
    return {
      hasError: true,
      message: error instanceof Error ? error.message : String(error),
      stack: "",
    };
  }

  componentDidCatch(error: unknown, info: ErrorInfo): void {
    // 兜底期间保留原始错误便于排查；不向外抛以避免二次卸载。
    console.error("[ErrorBoundary]", error, info.componentStack);
    this.setState({ stack: info.componentStack ?? "" });
  }

  private reload = () => {
    window.location.reload();
  };

  render() {
    if (!this.state.hasError) return this.props.children;
    return (
      <div className="error-boundary">
        <div className="error-boundary__card">
          <AlertTriangle size={26} className="error-boundary__icon" />
          <div className="error-boundary__title">界面出现异常</div>
          <div className="error-boundary__msg">{this.state.message || "渲染时发生未知错误"}</div>
          {this.state.stack && <div className="error-boundary__stack">{this.state.stack}</div>}
          <button className="btn" onClick={this.reload}>
            <RotateCcw size={14} /> 重新加载
          </button>
        </div>
      </div>
    );
  }
}
