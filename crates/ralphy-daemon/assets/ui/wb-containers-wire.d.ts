/* The reply of `GET /api/containers` (ADR-0105 D9, D17), as `api_containers.rs`
   and `ralphy-containers` write it. A field that a later daemon adds is
   optional, so an older peer is still read. */

export type EngineKind = "docker-linux" | "docker-windows" | "podman" | "wsl-containers";

export type EngineState =
  | "ready"
  | "no-access"
  | "stopped"
  | "socket-off"
  | "not-installed"
  | "not-reachable"
  | "not-supported";

export type EngineReason =
  | "timed-out"
  | "refused"
  | "bad-answer"
  | "no-connection"
  | "not-on-this-machine"
  | "not-on-this-system";

export type ContainerState =
  | "created"
  | "running"
  | "paused"
  | "restarting"
  | "exited"
  | "removing"
  | "dead"
  | "stopping"
  | "stopped"
  | "unknown";

export type ContainerPort = {
  private: number;
  /** The port of the host, when the port is published. */
  public: number | null;
  ip: string | null;
  protocol: "tcp" | "udp" | "sctp" | null;
};

export type ContainerCommand = {
  program: string;
  /** The arguments are never shown: a mark says that there are some. */
  arguments: { masked: boolean } | null;
};

export type ComposeProject = { project: string; service: string | null };

export type ContainerEntry = {
  id: string;
  name: string | null;
  image: string | null;
  command: ContainerCommand | null;
  state: ContainerState;
  /** The state in the words of the engine, such as `Up 3 hours (healthy)`. */
  status: string | null;
  /** In seconds since the Unix epoch. */
  created: number | null;
  ports: ContainerPort[];
  networks: string[];
  compose: ComposeProject | null;
};

export type EngineAnswer = {
  id: string | null;
  kind: EngineKind;
  state: EngineState;
  reason?: EngineReason;
  /** The error code or the exit code of an engine tunnel that failed. */
  code?: string;
  /** The address that failed, when the operator's settings name it. */
  endpoint?: string;
  version: string | null;
  cpus: number | null;
  /** In bytes. */
  memory: number | null;
  experimental: boolean;
  limited: boolean;
  containers: ContainerEntry[];
  /** The containers over the limit of one answer. */
  more: number;
};

export type DaemonContainers = {
  daemon: string | null;
  state: "on" | "off";
  engines: EngineAnswer[];
};

export type ContainersReply = { daemons: DaemonContainers[] };

/* The frames of the `containers` socket channel (ADR-0105 D13, D14). */

/** `containers.dirty`: the lists of one engine may have changed. */
export type ContainersDirty = { daemon: string | null; engine: string | null };

/** The load of one running container; `null` is a number the engine did not give. */
export type ContainerLoad = {
  id: string;
  /** A percent of one core: 150 is one core and a half. */
  cpu: number | null;
  /** In bytes, as are the other amounts; the amounts are totals, not rates. */
  memory: number | null;
  memory_limit: number | null;
  net_in: number | null;
  net_out: number | null;
  disk_read: number | null;
  disk_write: number | null;
  pids: number | null;
};

export type EngineLoad = { id: string | null; containers: ContainerLoad[] };

/** `containers.load`: one load sample of the engines that gave one. */
export type ContainersLoad = { daemon: string | null; at_ms: number; engines: EngineLoad[] };
