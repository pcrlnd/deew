import {
  afterEach,
  beforeEach,
  describe,
  expect,
  it,
  vi,
  type Mock,
} from "vitest"

import {
  RunClient,
  parseServerMessage,
  stateAction,
  type RunClientHandlers,
  type RunSocket,
} from "./run-client"

class FakeSocket implements RunSocket {
  readyState = 0
  binaryType: BinaryType = "blob"
  onopen: ((event: Event) => void) | null = null
  onmessage: ((event: MessageEvent) => void) | null = null
  onclose: ((event: CloseEvent) => void) | null = null
  onerror: ((event: Event) => void) | null = null
  sent: string[] = []
  closed = false
  send(data: string) {
    this.sent.push(data)
  }
  close() {
    this.closed = true
  }
  open() {
    this.readyState = 1
    this.onopen?.(new Event("open"))
  }
  receive(data: unknown) {
    this.onmessage?.({ data } as MessageEvent)
  }
  drop() {
    this.readyState = 3
    this.onclose?.(new Event("close") as CloseEvent)
  }
}

describe("parseServerMessage", () => {
  it("parses the server messages", () => {
    expect(
      parseServerMessage('{"type":"state","running":true,"args":["-i","a"]}')
    ).toEqual({ type: "state", running: true, args: ["-i", "a"] })
    expect(
      parseServerMessage('{"type":"state","running":false,"args":null}')
    ).toEqual({
      type: "state",
      running: false,
      args: null,
    })
    expect(parseServerMessage('{"type":"started","args":["x"]}')).toEqual({
      type: "started",
      args: ["x"],
    })
    expect(parseServerMessage('{"type":"exit","code":0}')).toEqual({
      type: "exit",
      code: 0,
    })
    expect(parseServerMessage('{"type":"exit","code":null}')).toEqual({
      type: "exit",
      code: null,
    })
    expect(parseServerMessage('{"type":"error","message":"boom"}')).toEqual({
      type: "error",
      message: "boom",
    })
    expect(
      parseServerMessage('{"type":"progress","data":"{\\"type\\":\\"done\\"}"}')
    ).toEqual({ type: "progress", data: '{"type":"done"}' })
  })
})

describe("stateAction", () => {
  it("attaches, reattaches or reports a lost job", () => {
    expect(stateAction(false, true)).toBe("attach")
    expect(stateAction(true, true)).toBe("reattach")
    expect(stateAction(true, false)).toBe("lost")
    expect(stateAction(false, false)).toBe("none")
  })
})

describe("RunClient", () => {
  let sockets: FakeSocket[]
  let handlers: {
    [K in keyof RunClientHandlers]-?: Mock<NonNullable<RunClientHandlers[K]>>
  }
  let client: RunClient

  beforeEach(() => {
    vi.useFakeTimers()
    sockets = []
    handlers = {
      onState: vi.fn<RunClientHandlers["onState"]>(),
      onStarted: vi.fn<RunClientHandlers["onStarted"]>(),
      onOutput: vi.fn<RunClientHandlers["onOutput"]>(),
      onExit: vi.fn<RunClientHandlers["onExit"]>(),
      onError: vi.fn<RunClientHandlers["onError"]>(),
      onProgress: vi.fn<RunClientHandlers["onProgress"]>(),
      onClose: vi.fn<NonNullable<RunClientHandlers["onClose"]>>(),
      onConnection: vi.fn<NonNullable<RunClientHandlers["onConnection"]>>(),
    }
    client = new RunClient({
      url: "ws://x/api/run",
      createSocket: () => {
        const socket = new FakeSocket()
        sockets.push(socket)
        return socket
      },
      handlers,
      backoff: { initial: 100, max: 400 },
    })
  })
  afterEach(() => {
    client.close()
    vi.useRealTimers()
  })

  it("uses arraybuffer frames and dispatches messages", () => {
    client.connect()
    const [socket] = sockets
    expect(socket.binaryType).toBe("arraybuffer")
    socket.open()
    socket.receive('{"type":"state","running":true,"args":["a"]}')
    socket.receive(new Uint8Array([104, 105]).buffer)
    socket.receive('{"type":"started","args":["b"]}')
    socket.receive('{"type":"exit","code":3}')
    socket.receive('{"type":"error","message":"nope"}')
    socket.receive('{"type":"progress","data":"line"}')
    socket.receive("garbage")
    expect(handlers.onState).toHaveBeenCalledWith(true, ["a"])
    expect(handlers.onOutput).toHaveBeenCalledWith(new Uint8Array([104, 105]))
    expect(handlers.onStarted).toHaveBeenCalledWith(["b"])
    expect(handlers.onExit).toHaveBeenCalledWith(3)
    expect(handlers.onError).toHaveBeenCalledWith("nope")
    expect(handlers.onProgress).toHaveBeenCalledWith("line")
  })

  it("reconnects with a growing, capped delay that resets on open", () => {
    client.connect()
    sockets[0].drop()
    expect(handlers.onClose).toHaveBeenLastCalledWith(false)
    vi.advanceTimersByTime(99)
    expect(sockets).toHaveLength(1)
    vi.advanceTimersByTime(1)
    expect(sockets).toHaveLength(2)
    sockets[1].drop()
    vi.advanceTimersByTime(199)
    expect(sockets).toHaveLength(2)
    vi.advanceTimersByTime(1)
    expect(sockets).toHaveLength(3)
    sockets[2].drop()
    vi.advanceTimersByTime(400)
    expect(sockets).toHaveLength(4)
    sockets[3].drop()
    vi.advanceTimersByTime(399)
    expect(sockets).toHaveLength(4)
    vi.advanceTimersByTime(1)
    expect(sockets).toHaveLength(5)
    sockets[4].open()
    sockets[4].drop()
    expect(handlers.onClose).toHaveBeenLastCalledWith(true)
    vi.advanceTimersByTime(100)
    expect(sockets).toHaveLength(6)
  })
})
