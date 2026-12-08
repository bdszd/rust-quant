import { useEffect, useMemo, useState } from "react";
import {
  Activity, ArrowDownRight, ArrowUpRight, ArrowRight, BarChart3, CheckCircle2,
  Clock3, Database, GitCompareArrows, LayoutDashboard, Play, RefreshCw,
  TrendingUp, Wallet, XCircle, LogOut, LockKeyhole, UserRound, ShieldCheck, Eye, EyeOff, Sun, Moon
} from "lucide-react";

type Dataset = { id: string; name: string; rows: number };
type StrategyType = "sma_cross" | "buy_and_hold" | "rsi_reversal" | "bollinger_reentry" | "atr_breakout" | "roc_momentum" | "kdj_cross" | "donchian_breakout";
type TaskStatus = "queued" | "running" | "succeeded" | "failed";
type Snapshot = {
  date: string; cash: number; position: number; close: number; market_value: number;
  average_cost: number; unrealized_pnl: number; realized_pnl: number; equity: number;
  daily_return: number; drawdown: number;
};
type Trade = {
  order_id: number; date: string; symbol: string; side: "buy" | "sell";
  quantity: number; price: number; fee: number;
};
type BacktestResult = {
  id: string; dataset: string; strategy: string; short_window: number | null;
  long_window: number | null; initial_cash: number; final_equity: number;
  total_return: number; annualized_return: number; max_drawdown: number;
  annualized_volatility: number; sharpe_ratio: number; win_rate: number;
  profit_factor: number; trade_count: number; closed_trade_count: number;
  trades: Trade[]; history: Snapshot[];
};
type BacktestTask = {
  id: string; dataset: string; strategy: string; status: TaskStatus;
  short_window: number | null; long_window: number | null;
  result: BacktestResult | null; error: string | null;
  execution_duration_ms: number | null;
};
type Page = "overview" | "new" | "datasets" | "history" | "compare";
type CurrentUser = { id: string; username: string; email: string; status: string; role: "admin" | "customer" };

const money = (value: number) => new Intl.NumberFormat("zh-CN", {
  style: "currency", currency: "CNY", maximumFractionDigits: 2
}).format(value);
const pct = (value: number) => `${(value * 100).toFixed(2)}%`;
const wait = (ms: number) => new Promise(resolve => window.setTimeout(resolve, ms));

export default function App() {
  const [page, setPage] = useState<Page>("overview");
  const [theme, setTheme] = useState<"light" | "dark">(() => localStorage.getItem("rq_theme") === "dark" ? "dark" : "light");
  const [token, setToken] = useState(() => sessionStorage.getItem("rq_session_token") ?? "");
  const [user, setUser] = useState<CurrentUser | null>(null);
  const [authReady, setAuthReady] = useState(false);
  const [showAuth, setShowAuth] = useState(false);
  const [authMode, setAuthMode] = useState<"login" | "register">("login");
  const [authIdentifier, setAuthIdentifier] = useState("");
  const [authPassword, setAuthPassword] = useState("");
  const [authUsername, setAuthUsername] = useState("");
  const [authEmail, setAuthEmail] = useState("");
  const [authNotice, setAuthNotice] = useState("");
  const [authError, setAuthError] = useState("");
  const [datasets, setDatasets] = useState<Dataset[]>([]);
  const [newDatasetName, setNewDatasetName] = useState("");
  const [newDatasetSource, setNewDatasetSource] = useState<"csv" | "tushare">("csv");
  const [creatingDataset, setCreatingDataset] = useState(false);
  const [datasetNotice, setDatasetNotice] = useState("");
  const [history, setHistory] = useState<BacktestTask[]>([]);
  const [dataset, setDataset] = useState("");
  const [symbol, setSymbol] = useState("000001.SZ");
  const [startDate, setStartDate] = useState("2006-01-04");
  const [endDate, setEndDate] = useState("2026-11-06");
  const [cash, setCash] = useState("100000");
  const [commission, setCommission] = useState("0.0003");
  const [slippage, setSlippage] = useState("0.0005");
  const [lotSize, setLotSize] = useState("100");
  const [stampDuty, setStampDuty] = useState("0.0005");
  const [minCommission, setMinCommission] = useState("5");
  const [mode, setMode] = useState("next_open");
  const [strategy, setStrategy] = useState<StrategyType>("sma_cross");
  const [shortWindow, setShortWindow] = useState("5");
  const [longWindow, setLongWindow] = useState("20");
  const [period, setPeriod] = useState("14");
  const [window, setWindow] = useState("20");
  const [oversold, setOversold] = useState("30");
  const [overbought, setOverbought] = useState("70");
  const [multiplier, setMultiplier] = useState("2");
  const [task, setTask] = useState<BacktestTask | null>(null);
  const [result, setResult] = useState<BacktestResult | null>(null);
  const [compareIds, setCompareIds] = useState<string[]>([]);
  const [apiOnline, setApiOnline] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");

  async function refreshAll(authToken = token) {
    try {
      const health = await fetch("/api/health");
      if (!health.ok) throw new Error("后端服务不可用");
      setApiOnline(true);
      if (!authToken) return;
      const headers = { Authorization: `Bearer ${authToken}` };
      const [datasetResponse, historyResponse] = await Promise.all([
        fetch("/api/datasets", { headers }), fetch("/api/backtests", { headers })
      ]);
      if (!datasetResponse.ok || !historyResponse.ok) throw new Error("读取工作台数据失败，请重新登录后重试");
      const items: Dataset[] = await datasetResponse.json();
      const tasks: BacktestTask[] = await historyResponse.json();
      // 该历史数据集不再向任何账户展示，也不出现在回测数据集选择器中。
      const visibleItems = items.filter(item => item.name.trim() !== "000001.SZ 2006-2026 日线行情");
      setDatasets(visibleItems);
      setHistory(tasks);
      setDataset(current => visibleItems.some(item => item.id === current) ? current : visibleItems[0]?.id ?? "");
    } catch (e) {
      setApiOnline(false);
      setError(e instanceof Error ? e.message : "无法连接后端");
    }
  }

  useEffect(() => {
    localStorage.setItem("rq_theme", theme);
  }, [theme]);

  useEffect(() => {
    const stored = sessionStorage.getItem("rq_session_token");
    if (!stored) { setAuthReady(true); return; }
    void (async () => {
      try {
        const response = await fetch("/api/auth/me", { headers: { Authorization: `Bearer ${stored}` } });
        if (!response.ok) throw new Error("会话已失效");
        const currentUser: CurrentUser = await response.json();
        setToken(stored);
        setUser(currentUser);
        await refreshAll(stored);
      } catch {
        sessionStorage.removeItem("rq_session_token");
        setToken("");
        setUser(null);
      } finally {
        setAuthReady(true);
      }
    })();
  }, []);

  async function authenticate(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setAuthError(""); setAuthNotice("");
    try {
      if (authMode === "register") {
        const response = await fetch("/api/auth/register", {
          method: "POST", headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ username: authUsername, email: authEmail, password: authPassword })
        });
        const body = await response.json();
        if (!response.ok) throw new Error(body.error ?? "注册失败");
        setAuthMode("login");
        setAuthIdentifier(authUsername);
        setAuthPassword("");
        setAuthNotice("注册成功，请使用刚创建的账户登录。");
        return;
      }
      const response = await fetch("/api/auth/login", {
        method: "POST", headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ identifier: authIdentifier, password: authPassword })
      });
      const body = await response.json();
      if (!response.ok) throw new Error(body.error ?? "登录失败");
      const issuedToken = String(body.token);
      const meResponse = await fetch("/api/auth/me", { headers: { Authorization: `Bearer ${issuedToken}` } });
      if (!meResponse.ok) throw new Error("登录成功，但读取账户信息失败");
      const currentUser: CurrentUser = await meResponse.json();
      sessionStorage.setItem("rq_session_token", issuedToken);
      setToken(issuedToken);
      setUser(currentUser);
      setAuthPassword("");
      setError("");
      await refreshAll(issuedToken);
    } catch (e) {
      setAuthError(e instanceof Error ? e.message : "认证请求失败");
    }
  }

  async function logout() {
    if (token) {
      try {
        await fetch("/api/auth/logout", { method: "POST", headers: { Authorization: `Bearer ${token}` } });
      } catch { /* 本地仍然清除凭据，服务端会话由过期时间兜底。 */ }
    }
    sessionStorage.removeItem("rq_session_token");
    setToken(""); setUser(null); setDatasets([]); setHistory([]);
    setResult(null); setTask(null); setPage("overview");
  }

  async function createDataset(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const name = newDatasetName.trim();
    if (!name) { setError("请输入数据集名称"); return; }
    setCreatingDataset(true);
    setError("");
    setDatasetNotice("");
    try {
      const response = await fetch("/api/datasets", {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: `Bearer ${token}` },
        body: JSON.stringify({ name, source_type: newDatasetSource })
      });
      const body = await response.json();
      if (!response.ok) throw new Error(body.error ?? "创建数据集失败");
      setNewDatasetName("");
      setDatasetNotice(`数据集“${body.name}”已创建。接下来可以向其中导入行情数据。`);
      await refreshAll();
    } catch (e) {
      setError(e instanceof Error ? e.message : "创建数据集失败");
    } finally {
      setCreatingDataset(false);
    }
  }

  async function openTask(item: BacktestTask) {
    setTask(item);
    setResult(item.result);
    setError(item.error ?? "");
    if (item.result) setPage("overview");
  }

  async function runBacktest(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!dataset) { setError("请先选择行情数据集"); return; }
    const initialCash = Number(cash);
    const commissionRate = Number(commission);
    const slippageRate = Number(slippage);
    const sharesPerLot = Number(lotSize);
    const stampDutyRate = Number(stampDuty);
    const minimumCommission = Number(minCommission);
    if (!Number.isFinite(initialCash) || initialCash <= 0) { setError("初始资金必须大于 0"); return; }
    if (![commissionRate, slippageRate, stampDutyRate].every(v => Number.isFinite(v) && v >= 0 && v < 1)) {
      setError("手续费率、滑点率和印花税率必须在 0 到 1 之间"); return;
    }
    if (!Number.isInteger(sharesPerLot) || sharesPerLot <= 0) { setError("每手股数必须是正整数"); return; }
    if (!Number.isFinite(minimumCommission) || minimumCommission < 0) { setError("最低佣金必须是非负数"); return; }
    if (strategy === "sma_cross") {
      const short = Number(shortWindow), long = Number(longWindow);
      if (!Number.isInteger(short) || !Number.isInteger(long) || short < 1 || long <= short) {
        setError("均线参数必须是正整数，且短周期小于长周期"); return;
      }
    }

    const indicatorPeriod = Number(period), indicatorWindow = Number(window);
    const lowerThreshold = Number(oversold), upperThreshold = Number(overbought);
    const indicatorMultiplier = Number(multiplier);
    if (["rsi_reversal", "atr_breakout", "roc_momentum", "kdj_cross"].includes(strategy) && (!Number.isInteger(indicatorPeriod) || indicatorPeriod < 1)) { setError("指标周期必须是正整数"); return; }
    if (["bollinger_reentry", "donchian_breakout"].includes(strategy) && (!Number.isInteger(indicatorWindow) || indicatorWindow < 1)) { setError("通道窗口必须是正整数"); return; }
    if (["rsi_reversal", "kdj_cross"].includes(strategy) && (!Number.isFinite(lowerThreshold) || !Number.isFinite(upperThreshold) || lowerThreshold < 0 || upperThreshold > 100 || lowerThreshold >= upperThreshold)) { setError("超卖阈值和超买阈值必须满足 0 ≤ 超卖 < 超买 ≤ 100"); return; }
    if (["bollinger_reentry", "atr_breakout"].includes(strategy) && (!Number.isFinite(indicatorMultiplier) || indicatorMultiplier <= 0)) { setError("指标倍数必须是有限的正数"); return; }

    setLoading(true); setError(""); setResult(null); setTask(null);
    try {
      const response = await fetch("/api/backtests", {
        method: "POST", headers: { "Content-Type": "application/json", Authorization: `Bearer ${token}` },
        body: JSON.stringify({
          dataset_id: dataset, symbols: [symbol], start_date: startDate, end_date: endDate,
          initial_cash: initialCash, commission_rate: commissionRate,
          slippage_rate: slippageRate, execution_mode: mode, strategy,
          lot_size: sharesPerLot, stamp_duty_rate: stampDutyRate,
          min_commission: minimumCommission,
          short_window: strategy === "sma_cross" ? Number(shortWindow) : null,
          long_window: strategy === "sma_cross" ? Number(longWindow) : null,
          period: indicatorPeriod, window: indicatorWindow,
          oversold: lowerThreshold, overbought: upperThreshold, multiplier: indicatorMultiplier
        })
      });
      const created: BacktestTask | { error: string } = await response.json();
      if (!response.ok) throw new Error("error" in created ? (created.error ?? "提交回测失败") : "提交回测失败");
      const taskId = (created as BacktestTask).id;
      setTask(created as BacktestTask);

      // POST 返回的是任务受理信息，不是回测结果。轮询持久化任务直到完成。
      for (let attempt = 0; attempt < 180; attempt++) {
        await wait(1000);
        const statusResponse = await fetch(`/api/backtests/${encodeURIComponent(taskId)}`, { headers: { Authorization: `Bearer ${token}` } });
        if (!statusResponse.ok) throw new Error("读取回测任务状态失败");
        const latest: BacktestTask = await statusResponse.json();
        setTask(latest);
        if (latest.status === "succeeded" && latest.result) {
          setResult(latest.result);
          await refreshAll();
          setPage("overview");
          return;
        }
        if (latest.status === "failed") throw new Error(latest.error ?? "回测执行失败");
      }
      throw new Error("回测仍在执行中，可在「回测历史」中查看任务状态");
    } catch (e) {
      setError(e instanceof Error ? e.message : "回测请求失败");
      await refreshAll();
    } finally {
      setLoading(false);
    }
  }

  const completed = history.filter(item => item.status === "succeeded" && item.result);
  const selectedDataset = datasets.find(item => item.id === dataset);
  const compareResults = useMemo(
    () => compareIds.map(id => history.find(item => item.id === id)?.result).filter((item): item is BacktestResult => Boolean(item)),
    [compareIds, history]
  );
  const comparisonRows: { label: string; value: (item: BacktestResult) => string }[] = [
    { label: "总收益率", value: item => pct(item.total_return) },
    { label: "年化收益率", value: item => pct(item.annualized_return) },
    { label: "最大回撤", value: item => pct(item.max_drawdown) },
    { label: "夏普比率", value: item => item.sharpe_ratio.toFixed(3) },
    { label: "胜率", value: item => pct(item.win_rate) },
    { label: "成交次数", value: item => String(item.trade_count) },
  ];

  const titles: Record<Page, string> = {
    overview: "平台首页", new: "创建回测", datasets: "数据中心",
    history: "回测记录", compare: "策略对比"
  };

  if (!authReady) return <div className="auth-loading">RUST QUANT <span>正在恢复登录状态…</span></div>;
  if (!user) {
    if (!showAuth) {
      return <LandingScreen
        onLogin={() => { setAuthMode("login"); setAuthError(""); setAuthNotice(""); setShowAuth(true); }}
        onRegister={() => { setAuthMode("register"); setAuthError(""); setAuthNotice(""); setShowAuth(true); }}
      />;
    }
    return <AuthScreen mode={authMode} setMode={mode => { setAuthMode(mode); setAuthError(""); setAuthNotice(""); }}
      identifier={authIdentifier} setIdentifier={setAuthIdentifier} password={authPassword} setPassword={setAuthPassword}
      username={authUsername} setUsername={setAuthUsername} email={authEmail} setEmail={setAuthEmail}
      notice={authNotice} error={authError} onSubmit={authenticate} onBack={() => setShowAuth(false)} />;
  }

  return (
    <div className={`app-shell theme-${theme}`}>
      <aside className="sidebar">
        <div className="brand"><div className="brand-mark"><Activity size={22}/></div><div><b>RUST QUANT</b><small>RESEARCH WORKSPACE</small></div></div>
        <div className="nav-caption">平台工作台</div>
        <NavItem active={page === "overview"} icon={<LayoutDashboard size={17}/>} onClick={() => setPage("overview")}>平台首页</NavItem>
        <NavItem active={page === "new"} icon={<Play size={17}/>} onClick={() => setPage("new")}>创建回测</NavItem>
        <NavItem active={page === "datasets"} icon={<Database size={17}/>} onClick={() => setPage("datasets")}>数据中心</NavItem>
        <NavItem active={page === "history"} icon={<Clock3 size={17}/>} onClick={() => setPage("history")}>回测历史</NavItem>
        <NavItem active={page === "compare"} icon={<GitCompareArrows size={17}/>} onClick={() => setPage("compare")}>策略对比</NavItem>
        <div className="sidebar-bottom"><span className={`status-dot ${apiOnline ? "online" : ""}`}/><div><b>{apiOnline ? "后端已连接" : "后端未连接"}</b><small>Axum · localhost:8000</small></div></div>
      </aside>

      <main className="main-area">
        <header className="topbar">
          <div><div className="eyebrow">QUANTITATIVE PLATFORM / V1</div><h1>{titles[page]}</h1><p>单股票日线研究与回测环境</p></div>
          <div className="header-actions">
            <span className="user-chip"><span className="user-avatar"><UserRound size={15}/></span><span><b>{user.username}</b><small>{user.role === "admin" ? "管理员" : "普通用户"}</small></span></span>
            <button className="button button-ghost theme-toggle" onClick={() => setTheme(current => current === "light" ? "dark" : "light")} title={theme === "light" ? "切换暗色模式" : "切换浅色模式"}>{theme === "light" ? <Moon size={15}/> : <Sun size={15}/>} {theme === "light" ? "暗色" : "浅色"}</button>
            <button className="button button-ghost" onClick={() => void refreshAll()}><RefreshCw size={15}/>刷新</button>
            <button className="button button-ghost" onClick={() => void logout()}><LogOut size={15}/>退出</button>
          </div>
        </header>
        {error && <div className="alert"><XCircle size={17}/>{error}</div>}

        {page === "new" && (
          <section className="content-grid">
            <div className="panel form-panel">
              <PanelTitle eyebrow="BACKTEST CONFIGURATION" title="回测参数"/>
              <form onSubmit={runBacktest}>
                <Field label="行情数据集">
                  <select value={dataset} onChange={e => setDataset(e.target.value)} required>
                    <option value="">选择一个数据集</option>
                    {datasets.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}
                  </select>
                </Field>
                <div className="dataset-hint"><Database size={14}/>{selectedDataset ? `包含 ${selectedDataset.rows.toLocaleString()} 条日线记录` : "行情从 PostgreSQL 数据库读取"}</div>
                <Field label="股票代码"><input value={symbol} onChange={e => setSymbol(e.target.value.toUpperCase())} required /></Field>
                <div className="two-col">
                  <Field label="开始日期"><input type="date" value={startDate} onChange={e => setStartDate(e.target.value)} required /></Field>
                  <Field label="结束日期"><input type="date" value={endDate} onChange={e => setEndDate(e.target.value)} required /></Field>
                </div>
                <Field label="初始资金"><input type="number" min="1" step="any" value={cash} onChange={e => setCash(e.target.value)}/></Field>
                <div className="two-col">
                  <Field label="手续费率"><input type="number" min="0" max="0.999999" step="any" value={commission} onChange={e => setCommission(e.target.value)}/><small>0.0003 = 0.03%</small></Field>
                  <Field label="滑点率"><input type="number" min="0" max="0.999999" step="any" value={slippage} onChange={e => setSlippage(e.target.value)}/><small>0.0005 = 0.05%</small></Field>
                </div>
                <div className="two-col">
                  <Field label="每手股数"><input type="number" min="1" step="1" value={lotSize} onChange={e => setLotSize(e.target.value)}/><small>A 股默认 100 股一手</small></Field>
                  <Field label="最低佣金（元）"><input type="number" min="0" step="any" value={minCommission} onChange={e => setMinCommission(e.target.value)}/><small>按每笔订单收取</small></Field>
                </div>
                <Field label="卖出印花税率"><input type="number" min="0" max="0.999999" step="any" value={stampDuty} onChange={e => setStampDuty(e.target.value)}/><small>当前默认 0.0005（0.05%），只对卖出收取</small></Field>
                <Field label="模拟成交时机">
                  <div className="segmented">
                    <button type="button" className={mode === "next_open" ? "chosen" : ""} onClick={() => setMode("next_open")}>次日开盘</button>
                    <button type="button" className={mode === "next_close" ? "chosen" : ""} onClick={() => setMode("next_close")}>次日收盘</button>
                  </div>
                </Field>
                <Field label="交易策略">
                  <select value={strategy} onChange={e => setStrategy(e.target.value as StrategyType)}>
                    <option value="sma_cross">SMA 双均线交叉</option>
                    <option value="buy_and_hold">买入并持有</option>
                    <option value="rsi_reversal">RSI 超买超卖反转</option>
                    <option value="bollinger_reentry">布林带回归</option>
                    <option value="atr_breakout">ATR 波动率突破</option>
                    <option value="roc_momentum">ROC 动量</option>
                    <option value="kdj_cross">KDJ 金叉死叉</option>
                    <option value="donchian_breakout">Donchian 通道突破</option>
                  </select>
                </Field>
                {strategy === "sma_cross" && <div className="two-col">
                  <Field label="短周期"><input type="number" min="1" step="1" value={shortWindow} onChange={e => setShortWindow(e.target.value)}/></Field>
                  <Field label="长周期"><input type="number" min="2" step="1" value={longWindow} onChange={e => setLongWindow(e.target.value)}/></Field>
                </div>}
                {( ["rsi_reversal", "atr_breakout", "roc_momentum", "kdj_cross"].includes(strategy)) && <Field label="指标周期"><input type="number" min="1" step="1" value={period} onChange={e => setPeriod(e.target.value)}/></Field>}
                {(["bollinger_reentry", "donchian_breakout"].includes(strategy)) && <Field label="通道窗口"><input type="number" min="1" step="1" value={window} onChange={e => setWindow(e.target.value)}/></Field>}
                {(["rsi_reversal", "kdj_cross"].includes(strategy)) && <div className="two-col">
                  <Field label="超卖阈值"><input type="number" min="0" max="99.99" step="any" value={oversold} onChange={e => setOversold(e.target.value)}/></Field>
                  <Field label="超买阈值"><input type="number" min="0.01" max="100" step="any" value={overbought} onChange={e => setOverbought(e.target.value)}/></Field>
                </div>}
                {(["bollinger_reentry", "atr_breakout"].includes(strategy)) && <Field label="波动倍数"><input type="number" min="0.01" step="any" value={multiplier} onChange={e => setMultiplier(e.target.value)}/></Field>}
                <div className="strategy-description">{strategyDescription(strategy)}</div>
                <button className="button button-primary submit-button" type="submit" disabled={loading || !apiOnline || !dataset}><Play size={16}/>{loading ? "回测执行中…" : "提交并运行回测"}</button>
                {task && <div className="task-state"><span className={`state-badge ${task.status}`}>{task.status}</span><span>{task.id}</span></div>}
              </form>
            </div>
            <div className="panel guidance-panel"><div className="illustration"><BarChart3 size={34}/></div><h2>从行情到回测报告</h2><p>选择一个数据集并设置资金、费用和策略参数。任务会进入后端队列，完成后自动展示结果。</p><div className="flow"><span>01 参数配置</span><i/><span>02 Rust 引擎</span><i/><span>03 绩效报告</span></div><div className="note-box">当前回测策略执行器每次处理一个股票的日线行情。成交价格、整手数量、最低佣金、卖出印花税、滑点和每日账户估值均由回测核心统一计算。</div></div>
          </section>
        )}

        {page === "datasets" && <section className="panel dataset-manager">
          <div className="dataset-manager-heading">
            <PanelTitle eyebrow="MARKET DATA" title="行情数据集"/>
            <p className="muted-copy">创建独立的数据集容器，再向其中导入 CSV 或 Tushare 行情。创建数据集本身不会自动生成行情记录。</p>
          </div>
          <form className="dataset-create-form" onSubmit={createDataset}>
            <Field label="数据集名称">
              <input value={newDatasetName} onChange={event => setNewDatasetName(event.target.value)} maxLength={120} placeholder="例如：我的 A 股日线数据" required/>
            </Field>
            <Field label="数据来源">
              <select value={newDatasetSource} onChange={event => setNewDatasetSource(event.target.value as "csv" | "tushare")}>
                <option value="csv">CSV 文件</option>
                <option value="tushare">Tushare</option>
              </select>
            </Field>
            <button className="button button-primary" type="submit" disabled={creatingDataset || !apiOnline}>
              <Database size={15}/>{creatingDataset ? "创建中…" : "创建数据集"}
            </button>
          </form>
          {datasetNotice && <div className="dataset-notice"><CheckCircle2 size={16}/>{datasetNotice}</div>}
          <div className="dataset-list-heading"><b>已有数据集</b><span>{datasets.length} 个</span></div>
          {datasets.length === 0 ? <Empty title="还没有可用数据集" text="创建数据集后，再导入对应的日线行情。"/> :
            <div className="data-grid">{datasets.map(item => <div className="dataset-card" key={item.id}><div className="dataset-icon"><Database size={18}/></div><div><b>{item.name}</b></div><strong>{item.rows.toLocaleString()} <small>bars</small></strong><button className="button button-ghost" onClick={() => {setDataset(item.id);setPage("new");}}>用于回测</button></div>)}</div>}
        </section>}

        {page === "history" && <section className="panel">
          <PanelTitle eyebrow="PERSISTED TASKS" title="最近回测任务"/>
          {history.length === 0 ? <Empty title="暂无回测记录" text="运行第一次回测后，任务会保存在 PostgreSQL 中。"/> :
            <div className="table-wrap"><table><thead><tr><th>任务 ID</th><th>数据集</th><th>策略</th><th>状态</th><th>收益率</th><th>执行耗时</th><th/></tr></thead><tbody>
              {history.map(item => <tr key={item.id}><td className="mono">{item.id}</td><td>{item.dataset}</td><td>{strategyName(item.strategy)}</td><td><span className={`state-badge ${item.status}`}>{item.status}</span></td><td className={item.result && item.result.total_return >= 0 ? "positive" : "negative"}>{item.result ? pct(item.result.total_return) : "—"}</td><td>{item.execution_duration_ms == null ? "—" : `${item.execution_duration_ms} ms`}</td><td><button className="text-button" onClick={() => void openTask(item)}>查看</button></td></tr>)}
            </tbody></table></div>}
        </section>}

        {page === "compare" && <section className="panel">
          <PanelTitle eyebrow="PERFORMANCE COMPARISON" title="策略与参数对比"/>
          <p className="muted-copy">选择已完成的回测任务，横向比较收益和风险指标。</p>
          <div className="compare-picker">{completed.map(item => <label key={item.id}><input type="checkbox" checked={compareIds.includes(item.id)} onChange={e => setCompareIds(current => e.target.checked ? [...current, item.id].slice(-4) : current.filter(id => id !== item.id))}/><span>{strategyName(item.strategy)} · {item.dataset} · {item.id.slice(-8)}</span></label>)}</div>
          {compareResults.length > 0 ? <div className="table-wrap"><table><thead><tr><th>指标</th>{compareResults.map(r => <th key={r.id}>{strategyName(r.strategy)}<small className="table-sub">{r.id.slice(-8)}</small></th>)}</tr></thead><tbody>
            {comparisonRows.map(row => <tr key={row.label}><td>{row.label}</td>{compareResults.map(r => <td key={r.id}>{row.value(r)}</td>)}</tr>)}
          </tbody></table></div> : <Empty title="选择回测结果" text="最多选择 4 次已完成的回测进行比较。"/>}
        </section>}

        {page === "overview" && <>
          {!result ? <section className="overview-grid">
            <div className="panel welcome-panel"><span className="kicker">RUST QUANT · INVESTMENT RESEARCH</span><h2>让每一个策略想法，都有数据和结果支撑。</h2><p>统一管理 A 股日线数据集，配置交易规则并提交异步回测。任务和结果与当前账户绑定，随时回看与比较。</p><button className="button button-primary" onClick={() => setPage("new")}><Play size={16}/>进入回测工作台</button></div>
            <div className="panel quick-stats"><div><span>数据集</span><b>{datasets.length}</b></div><div><span>已完成回测</span><b>{completed.length}</b></div><div><span>任务总数</span><b>{history.length}</b></div></div>
            <div className="panel recent-panel"><PanelTitle eyebrow="RECENT ACTIVITY" title="最近回测"/>{history.slice(0,5).length ? history.slice(0,5).map(item => <button className="recent-row" key={item.id} onClick={() => void openTask(item)}><span><b>{strategyName(item.strategy)}</b><small>{item.dataset} · {item.id.slice(-8)}</small></span><span className={`state-badge ${item.status}`}>{item.status}</span></button>) : <Empty title="暂无任务" text="创建回测后，最近任务会显示在这里。"/>}</div>
          </section> : <ResultView result={result} task={task} onBack={() => setPage("history")}/>}
        </>}

        <footer>RUST QUANT · QUANTITATIVE RESEARCH PLATFORM</footer>
      </main>
    </div>
  );
}

function LandingScreen({onLogin,onRegister}:{onLogin:()=>void;onRegister:()=>void}) {
  return <div className="landing-page">
    <header className="site-nav">
      <a className="site-brand" href="#" aria-label="Rust Quant 首页">
        <span className="site-brand-mark"><Activity size={21}/></span>
        <span><b>RUST QUANT</b><small>QUANTITATIVE RESEARCH</small></span>
      </a>
      <nav className="site-links" aria-label="主导航">
        <a href="#capabilities">平台能力</a>
        <a href="#workflow">研究流程</a>
        <a href="#principles">设计原则</a>
      </nav>
      <div className="site-actions">
        <button className="site-login" onClick={onLogin}>登录</button>
        <button className="site-register" onClick={onRegister}>创建账户 <ArrowRight size={15}/></button>
      </div>
    </header>

    <main>
      <section className="landing-hero">
        <div className="hero-copy">
          <div className="hero-kicker"><span/> A-SHARE QUANTITATIVE RESEARCH</div>
          <h1>让策略想法，<br/><em>经得起数据验证。</em></h1>
          <p className="hero-description">从 A 股日线行情出发，配置交易规则、运行策略回测，并用清晰的绩效指标检验每一个研究假设。</p>
          <div className="hero-actions">
            <button className="hero-primary" onClick={onRegister}>开始研究 <ArrowRight size={17}/></button>
            <button className="hero-secondary" onClick={onLogin}>登录工作台</button>
          </div>
          <div className="hero-assurance">
            <span><Database size={15}/> 统一行情数据</span>
            <span><Activity size={15}/> Rust 回测引擎</span>
            <span><ShieldCheck size={15}/> 账户数据隔离</span>
          </div>
        </div>

        <div className="hero-visual" aria-label="量化研究工作台示意图">
          <div className="visual-glow"/>
          <div className="market-window">
            <div className="window-top">
              <div className="window-dots"><i/><i/><i/></div>
              <span>RESEARCH / OVERVIEW</span>
              <span className="window-live"><i/> SYSTEM DESIGN</span>
            </div>
            <div className="window-heading"><div><small>PORTFOLIO PERFORMANCE</small><b>策略表现概览</b></div><span>模拟研究</span></div>
            <div className="window-metrics">
              <div><small>累计净值</small><b>1.284</b><em>示意数据</em></div>
              <div><small>最大回撤</small><b>—</b><em>风险指标</em></div>
              <div><small>策略状态</small><b className="metric-ready">READY</b><em>等待运行</em></div>
            </div>
            <div className="visual-chart-head"><span>净值曲线示意</span><small>ILLUSTRATIVE · NOT LIVE DATA</small></div>
            <svg className="visual-chart" viewBox="0 0 560 190" role="img" aria-label="示意性的净值曲线">
              <defs><linearGradient id="curveFill" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stopColor="#b9e77b" stopOpacity=".24"/><stop offset="100%" stopColor="#b9e77b" stopOpacity="0"/></linearGradient></defs>
              <path className="chart-area" d="M0 153 C35 145 42 132 73 139 S119 116 145 124 S184 95 216 109 S259 81 286 94 S323 67 354 81 S399 48 425 65 S467 35 493 49 S533 25 560 18 L560 190 L0 190 Z"/>
              <path className="chart-line" d="M0 153 C35 145 42 132 73 139 S119 116 145 124 S184 95 216 109 S259 81 286 94 S323 67 354 81 S399 48 425 65 S467 35 493 49 S533 25 560 18"/>
              <line className="chart-marker" x1="425" y1="0" x2="425" y2="190"/>
              <circle className="chart-point" cx="425" cy="65" r="5"/>
            </svg>
            <div className="visual-axis"><span>研究起点</span><span>策略验证区间</span><span>结束日期</span></div>
            <div className="window-bottom"><span><i/> 数据与回测分层管理</span><span>RUST QUANT ENGINE</span></div>
          </div>
          <div className="floating-note"><span className="floating-icon"><TrendingUp size={18}/></span><span><b>Research, not guesswork.</b><small>以可复现结果支持判断</small></span></div>
        </div>
      </section>

      <div className="landing-strip">
        <span>BUILT FOR SYSTEMATIC RESEARCH</span><i/><span>MARKET DATA</span><i/><span>BACKTEST ENGINE</span><i/><span>PERFORMANCE ANALYTICS</span>
      </div>

      <section className="landing-section capabilities" id="capabilities">
        <div className="section-intro">
          <span className="section-kicker">ONE WORKSPACE · THREE CORE CAPABILITIES</span>
          <h2>研究所需的关键环节，<br/>在一个工作空间里完成。</h2>
          <p>把数据准备、策略执行和结果分析连接起来，让研究过程有迹可循。</p>
        </div>
        <div className="capability-grid">
          <article className="capability-card">
            <div className="capability-icon"><Database size={21}/></div><span>01 / MARKET DATA</span>
            <h3>行情数据管理</h3><p>统一管理平台行情数据集。回测任务从数据库读取日线数据，避免研究过程依赖本地临时文件。</p>
            <b>集中存储 · 按需读取</b>
          </article>
          <article className="capability-card">
            <div className="capability-icon"><Play size={21}/></div><span>02 / BACKTEST</span>
            <h3>策略回测执行</h3><p>配置股票、日期区间、资金与交易成本，提交任务后由后端异步执行 Rust 回测计算。</p>
            <b>参数明确 · 任务持久化</b>
          </article>
          <article className="capability-card">
            <div className="capability-icon"><BarChart3 size={21}/></div><span>03 / ANALYTICS</span>
            <h3>绩效与风险分析</h3><p>查看收益率、最大回撤、夏普比率、成交记录和账户净值变化，比较不同策略表现。</p>
            <b>结果可追踪 · 指标可比较</b>
          </article>
        </div>
      </section>

      <section className="workflow-section" id="workflow">
        <div className="workflow-inner">
          <div><span className="section-kicker">A CLEAR RESEARCH LOOP</span><h2>从一个假设，<br/>走向一份可检查的结果。</h2><p>研究流程不是一个黑箱：输入参数、执行任务、保存结果，每一步都能在工作台中找到对应记录。</p></div>
          <div className="workflow-steps">
            <div><b>01</b><span><strong>定义研究条件</strong><small>选择数据集、股票与时间区间</small></span><ArrowRight size={17}/></div>
            <div><b>02</b><span><strong>运行策略回测</strong><small>提交任务，由后端队列调度执行</small></span><ArrowRight size={17}/></div>
            <div><b>03</b><span><strong>检查研究结果</strong><small>分析绩效指标、交易与净值曲线</small></span><ArrowRight size={17}/></div>
          </div>
        </div>
      </section>

      <section className="principles-section" id="principles">
        <div><span className="section-kicker">ENGINEERED FOR CLARITY</span><h2>让研究过程本身，<br/>也值得信任。</h2></div>
        <div className="principle-list">
          <div><ShieldCheck size={20}/><span><b>账户边界清晰</b><small>用户通过认证访问工作台，任务与结果按账户权限管理。</small></span></div>
          <div><Activity size={20}/><span><b>执行过程可追踪</b><small>回测任务具有状态与持久化记录，不把受理请求误当成最终结果。</small></span></div>
          <div><Database size={20}/><span><b>数据来源明确</b><small>行情数据集中存储，回测从统一的数据接口读取。</small></span></div>
        </div>
      </section>

      <section className="landing-cta">
        <span className="section-kicker">START WITH A TESTABLE IDEA</span>
        <h2>下一步，让数据回答问题。</h2>
        <p>进入研究工作台，开始配置你的第一次回测。</p>
        <button className="hero-primary" onClick={onRegister}>创建账户并开始 <ArrowRight size={17}/></button>
      </section>
    </main>

    <footer className="site-footer"><a className="site-brand" href="#"><span className="site-brand-mark"><Activity size={18}/></span><span><b>RUST QUANT</b><small>QUANTITATIVE RESEARCH</small></span></a><span>DATA · STRATEGY · EVIDENCE</span><span>© RUST QUANT</span></footer>
  </div>;
}

function AuthScreen({mode,setMode,identifier,setIdentifier,password,setPassword,username,setUsername,email,setEmail,notice,error,onSubmit,onBack}:{
  mode:"login"|"register"; setMode:(mode:"login"|"register")=>void;
  identifier:string;setIdentifier:(value:string)=>void;password:string;setPassword:(value:string)=>void;
  username:string;setUsername:(value:string)=>void;email:string;setEmail:(value:string)=>void;
  notice:string;error:string;onSubmit:(event:React.FormEvent<HTMLFormElement>)=>void;onBack:()=>void;
}) {
  const [showPassword, setShowPassword] = useState(false);
  return <main className="auth-page">
    <section className="auth-card">
      <button className="auth-back" type="button" onClick={onBack}>← 返回平台首页</button>
      <div className="auth-brand"><div className="brand-mark"><Activity size={23}/></div><div><b>RUST QUANT</b><small>QUANTITATIVE RESEARCH PLATFORM</small></div></div>
      <span className="kicker">{mode === "login" ? "WELCOME BACK" : "CREATE YOUR ACCOUNT"}</span>
      <h1>{mode === "login" ? "登录研究平台" : "创建平台账户"}</h1>
      <p className="auth-description">管理行情数据集、运行策略回测，并持续跟踪研究结果。</p>
      {notice && <div className="auth-notice">{notice}</div>}
      {error && <div className="alert"><XCircle size={16}/>{error}</div>}
      <form onSubmit={onSubmit} onKeyDown={event => {
        if (event.key === "Enter" && !event.nativeEvent.isComposing && mode === "login") {
          event.preventDefault();
          event.currentTarget.requestSubmit();
        }
      }}>
        {mode === "register" ? <>
          <Field label="用户名"><input value={username} onChange={event=>setUsername(event.target.value)} autoComplete="username" required maxLength={50}/></Field>
          <Field label="邮箱"><input type="email" value={email} onChange={event=>setEmail(event.target.value)} autoComplete="email" required maxLength={255}/></Field>
        </> : <Field label="用户名或邮箱"><input value={identifier} onChange={event=>setIdentifier(event.target.value)} autoComplete="username" required/></Field>}
        <Field label="密码"><div className="password-field">
          <input type={showPassword ? "text" : "password"} value={password} onChange={event=>setPassword(event.target.value)} autoComplete={mode === "login" ? "current-password" : "new-password"} required minLength={mode === "register" ? 8 : undefined} maxLength={128}/>
          <button className="password-toggle" type="button" onClick={() => setShowPassword(value => !value)} aria-label={showPassword ? "隐藏密码" : "显示密码"} title={showPassword ? "隐藏密码" : "显示密码"}>{showPassword ? <EyeOff size={18}/> : <Eye size={18}/>}</button>
        </div></Field>
        <button className="button button-primary auth-submit" type="submit"><LockKeyhole size={16}/>{mode === "login" ? "登录" : "注册账户"}</button>
      </form>
      <div className="auth-switch">{mode === "login" ? "还没有账户？" : "已经有账户？"}<button onClick={()=>setMode(mode === "login" ? "register" : "login")}>{mode === "login" ? "立即注册" : "返回登录"}</button></div>
    </section>
    <aside className="auth-aside"><div className="auth-orbit"><Activity size={56}/></div><span className="kicker">RESEARCH WITH DISCIPLINE</span><h2>从市场数据，到策略验证。</h2><p>面向 A 股日线研究的量化工作空间。数据、回测任务与研究结果在账户下统一管理。</p><div className="auth-points"><span><Database size={15}/>统一行情数据集</span><span><BarChart3 size={15}/>异步回测与绩效报告</span><span><ShieldCheck size={15}/>账户数据隔离</span></div></aside>
  </main>;
}

function strategyName(name: string) {
  const names: Record<string, string> = {
    sma_cross: "SMA 双均线", buy_and_hold: "买入持有", rsi_reversal: "RSI 超买超卖反转",
    bollinger_reentry: "布林带回归", atr_breakout: "ATR 波动率突破", roc_momentum: "ROC 动量",
    kdj_cross: "KDJ 金叉死叉", donchian_breakout: "Donchian 通道突破"
  };
  return names[name] ?? name;
}
function strategyDescription(strategy: StrategyType) {
  const descriptions: Record<StrategyType, string> = {
    sma_cross: "短期均线上穿长期均线时买入，下穿时卖出。信号在收盘后生成，下一交易日执行。",
    buy_and_hold: "首次行情产生买入信号，后续持续持有，不主动卖出。",
    rsi_reversal: "RSI 从超卖区向上穿出时买入，从超买区向下穿出时卖出。",
    bollinger_reentry: "收盘价从布林带下轨外重新回到通道内时买入，从上轨外回到通道内时卖出。",
    atr_breakout: "价格相对上一交易日收盘价突破 ATR 波动幅度时产生方向信号。",
    roc_momentum: "ROC 上穿零轴时买入，下穿零轴时卖出。",
    kdj_cross: "K 线上穿 D 线且处于超卖区域时买入，下穿且处于超买区域时卖出。",
    donchian_breakout: "收盘价突破此前窗口最高价时买入，跌破此前窗口最低价时卖出。"
  };
  return descriptions[strategy];
}
function NavItem({active,icon,children,onClick}:{active:boolean;icon:React.ReactNode;children:React.ReactNode;onClick:()=>void}) {
  return <button className={`nav-item ${active ? "active" : ""}`} onClick={onClick}>{icon}{children}</button>;
}
function Field({label,children}:{label:string;children:React.ReactNode}) { return <label className="field"><span>{label}</span>{children}</label>; }
function PanelTitle({eyebrow,title}:{eyebrow:string;title:string}) { return <div className="panel-title"><span className="kicker">{eyebrow}</span><h2>{title}</h2></div>; }
function Empty({title,text}:{title:string;text:string}) { return <div className="empty-state"><div className="empty-icon"><BarChart3 size={24}/></div><b>{title}</b><p>{text}</p></div>; }

function ResultView({result,task,onBack}:{result:BacktestResult;task:BacktestTask|null;onBack:()=>void}) {
  const points = result.history;
  return <section className="report">
    <div className="report-heading"><div><span className="kicker">BACKTEST REPORT</span><h2>{strategyName(result.strategy)} <small>{result.dataset}</small></h2><p className="muted-copy">任务 {result.id} · {points[0]?.date ?? "—"} 至 {points[points.length-1]?.date ?? "—"} · {task?.execution_duration_ms ?? "—"} ms</p></div><button className="button button-ghost" onClick={onBack}>查看历史</button></div>
    <div className="metric-grid">
      <Metric label="最终资产" value={money(result.final_equity)} detail={`初始资金 ${money(result.initial_cash)}`} icon={<Wallet size={17}/>}/>
      <Metric label="总收益率" value={pct(result.total_return)} detail="相对初始资金" icon={result.total_return >= 0 ? <ArrowUpRight size={17}/> : <ArrowDownRight size={17}/>} positive={result.total_return >= 0}/>
      <Metric label="年化收益率" value={pct(result.annualized_return)} detail="按 252 个交易日折算" icon={<TrendingUp size={17}/>}/>
      <Metric label="最大回撤" value={pct(result.max_drawdown)} detail="净值峰值至后续低点" icon={<ArrowDownRight size={17}/>}/>
      <Metric label="夏普比率" value={result.sharpe_ratio.toFixed(3)} detail="无风险利率按 0 处理" icon={<Activity size={17}/>}/>
      <Metric label="年化波动率" value={pct(result.annualized_volatility)} detail="日收益率标准差年化" icon={<Activity size={17}/>}/>
      <Metric label="胜率" value={pct(result.win_rate)} detail={`${result.closed_trade_count} 笔已平仓交易`} icon={<CheckCircle2 size={17}/>}/>
      <Metric label="成交次数" value={String(result.trade_count)} detail={`盈亏比 ${result.profit_factor >= 999 ? "∞" : result.profit_factor.toFixed(2)}`} icon={<BarChart3 size={17}/>}/>
    </div>
    <div className="panel chart-panel"><PanelTitle eyebrow="EQUITY CURVE" title="账户净值曲线"/><LineChart values={points.map(p => p.equity)} dates={points.map(p => p.date)} format={money}/></div>
    <div className="panel chart-panel"><PanelTitle eyebrow="DRAWDOWN" title="回撤曲线"/><LineChart values={points.map(p => -p.drawdown * 100)} dates={points.map(p => p.date)} format={v => `${v.toFixed(2)}%`} zeroBased/></div>
    <div className="panel table-panel"><PanelTitle eyebrow="EXECUTIONS" title="成交记录"/>{result.trades.length ? <div className="table-wrap"><table><thead><tr><th>日期</th><th>代码</th><th>方向</th><th>数量</th><th>成交价</th><th>手续费</th></tr></thead><tbody>{result.trades.map(t => <tr key={t.order_id}><td>{t.date}</td><td>{t.symbol}</td><td className={t.side === "buy" ? "positive" : "negative"}>{t.side === "buy" ? "买入" : "卖出"}</td><td>{t.quantity}</td><td>{money(t.price)}</td><td>{money(t.fee)}</td></tr>)}</tbody></table></div> : <p className="muted-copy">本次回测没有产生成交。</p>}</div>
    <div className="panel table-panel"><PanelTitle eyebrow="DAILY PORTFOLIO" title="每日账户快照"/><div className="table-wrap history-table"><table><thead><tr><th>日期</th><th>收盘价</th><th>持仓</th><th>平均成本</th><th>现金</th><th>市值</th><th>账户资产</th><th>当日收益</th><th>回撤</th></tr></thead><tbody>{points.map(p => <tr key={p.date}><td>{p.date}</td><td>{money(p.close)}</td><td>{p.position}</td><td>{p.average_cost ? money(p.average_cost) : "—"}</td><td>{money(p.cash)}</td><td>{money(p.market_value)}</td><td>{money(p.equity)}</td><td>{pct(p.daily_return)}</td><td>{pct(p.drawdown)}</td></tr>)}</tbody></table></div></div>
  </section>;
}

function Metric({label,value,detail,icon,positive}:{label:string;value:string;detail:string;icon:React.ReactNode;positive?:boolean}) {
  return <div className="metric-card"><div className="metric-top"><span>{label}</span><i>{icon}</i></div><strong className={positive === undefined ? "" : positive ? "positive" : "negative"}>{value}</strong><small>{detail}</small></div>;
}
function LineChart({values,dates,format,zeroBased=false}:{values:number[];dates:string[];format:(n:number)=>string;zeroBased?:boolean}) {
  const [hoverIndex, setHoverIndex] = useState<number | null>(null);
  if (values.length < 2) return <Empty title="数据点不足" text="至少需要两个交易日才能绘制曲线。"/>;
  const min = zeroBased ? Math.min(0,...values) : Math.min(...values);
  const max = Math.max(...values);
  const range = max - min || 1;
  const pointX = (index:number) => (index/(values.length-1))*1000;
  const pointY = (value:number) => 90-((value-min)/range)*80;
  const path = values.map((value,index) => `${pointX(index)},${pointY(value)}`).join(" ");
  const activeX = hoverIndex === null ? 0 : pointX(hoverIndex);
  const activeY = hoverIndex === null ? 0 : pointY(values[hoverIndex]);
  return <div className="chart-visual">
    <div className="chart-labels"><span>{format(max)}</span><span>{format(min)}</span></div>
    {hoverIndex !== null && <div className="chart-hover-readout"><b>{dates[hoverIndex]}</b><strong>{format(values[hoverIndex])}</strong><span>{hoverIndex+1} / {values.length}</span></div>}
    <svg className="line-chart" viewBox="0 0 1000 100" preserveAspectRatio="none" shapeRendering="geometricPrecision"
      onMouseMove={event => {
        const bounds = event.currentTarget.getBoundingClientRect();
        const ratio = Math.max(0,Math.min(1,(event.clientX-bounds.left)/bounds.width));
        setHoverIndex(Math.round(ratio*(values.length-1)));
      }}
      onMouseLeave={() => setHoverIndex(null)}>
      <line x1="0" y1="10" x2="1000" y2="10"/><line x1="0" y1="50" x2="1000" y2="50"/><line x1="0" y1="90" x2="1000" y2="90"/>
      <polyline points={path}/>
      {hoverIndex !== null && <>
        <line className="chart-crosshair" x1={activeX} y1="5" x2={activeX} y2="95"/>
        <circle className="chart-hover-point" cx={activeX} cy={activeY} r="2.2"/>
      </>}
    </svg>
    <div className="chart-dates"><span>{dates[0]}</span><span>{dates[dates.length-1]}</span></div>
  </div>;
}
