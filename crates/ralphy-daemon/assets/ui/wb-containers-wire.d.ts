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
