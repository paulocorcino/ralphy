/* The reply of `GET /api/containers` (ADR-0105 D9, D17), as `api_containers.rs`
   and `ralphy-containers` write it. A field that a later daemon adds is
   optional, so an older peer is still read. */

import type { EngineRemoved, EngineRemoving, RemovedKind } from "./wb-containers-removal-wire.d.ts";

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
  /** Windows chose the port of the host, and no one says which one it is. */
  chosen_by_windows?: boolean;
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

/** Whether a shell can be opened: `program` is the one that is missing. */
export type ShellOffer = { state: "ready" } | { state: "no-program"; program: string };

export type EngineAnswer = {
  id: string | null;
  /** The version of `wslc`, for WSL containers. */
  program_version?: string;
  kind: EngineKind;
  state: EngineState;
  reason?: EngineReason;
  /** The error code or the exit code of an engine tunnel that failed. */
  code?: string;
  /** What the engine said about the failure; only this page may show it. */
  engine_text?: string;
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
  /** Only of an engine that is ready. */
  shell?: ShellOffer;
  /** Whether the machine of its daemon runs it. */
  runs_here?: boolean;
  /** What its daemon removes with no page that waits; a daemon that is too old gives none. */
  removes?: RemovedKind[];
  removing?: EngineRemoving;
  removed?: EngineRemoved;
  /** Only of a read of `kind=counts`. */
  counts?: ListCounts;
  /** Only of a read of that list; a daemon that is too old gives none. */
  images?: EngineImage[];
  volumes?: EngineVolume[];
  networks?: EngineNetwork[];
};

export type DaemonContainers = {
  daemon: string | null;
  /** After `off`, the states of a peer that gave no list: the daemon of the page says them.
   * A `newer` peer needs an update of that daemon. */
  state: "on" | "off" | "no-answer" | "needs-update" | "newer" | "token-refused";
  engines: EngineAnswer[];
  /** The engines of another row that this daemon reaches too. */
  also_here?: string[];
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

/* The reply of `GET /api/containers/detail` (ADR-0105 D9, D17). */

/** A value that exists and may not be shown. */
export type Masked = { masked: boolean };

export type ContainerHealth = {
  status: "starting" | "healthy" | "unhealthy" | null;
  /** The checks that failed since the last good one. */
  failing: number | null;
  check: Masked | null;
  interval_ms: number | null;
  last: { ended: number | null; exit_code: number | null; output: Masked | null } | null;
};

export type ContainerRestart = {
  policy: "no" | "always" | "unless-stopped" | "on-failure";
  retries: number | null;
  /** How often the engine started the container again. */
  count: number | null;
};

export type ContainerLimits = {
  cpus: number | null;
  /** In bytes. */
  memory: number | null;
  pids: number | null;
};

export type ContainerMount = {
  kind: string | null;
  /** The name of a volume. */
  name: string | null;
  source: Masked | null;
  destination: string | null;
  read_only: boolean;
};

export type ContainerVariable = { name: string; value: Masked | null };

export type ContainerLabel = { key: string; value: Masked };

export type ContainerDetail = {
  id: string;
  name: string | null;
  image: string | null;
  command: ContainerCommand | null;
  state: ContainerState;
  /** Of a container that ended. */
  exit_code: number | null;
  /** In seconds since the Unix epoch, as the two after it. */
  created: number | null;
  started: number | null;
  finished: number | null;
  health: ContainerHealth | null;
  restart: ContainerRestart | null;
  /** The container is gone once it stops. */
  auto_remove?: boolean;
  limits: ContainerLimits;
  compose: ComposeProject | null;
  ports: ContainerPort[];
  networks: string[];
  mounts: ContainerMount[];
  environment: ContainerVariable[];
  labels: ContainerLabel[];
  /** Items of the lists are left out, to stay under the size limit. */
  truncated: boolean;
};

export type ReadFailure = {
  state: EngineState;
  reason?: EngineReason;
  code?: string;
  /** As that of an engine. */
  engine_text?: string;
  /** The name of the container that the read failed on. */
  container?: string;
};

/** The reply names what was asked, so a late one is told from the current one. */
export type DetailReply = { daemon: string | null; engine: string; id: string } & (
  | { state: "ready"; container: ContainerDetail }
  | { state: "no-container" | "no-engine" | "off" }
  | { state: "not-read"; failure: ReadFailure }
);

/** The reply of an Engine verb: `engine_text` is what the engine said about a failure, and
 * `left_stopped` says that a restart stopped the container and did not start it again. */
export type OperationReply = DaemonReply & { engine_text?: string; left_stopped?: boolean };

/* The reply of `GET /api/containers/origin` (ADR-0105 D17, D18). */

/** A file as a project of the host that answers, and a path inside it. */
export type ProjectFile = { repo: string; path: string };

export type ComposeOrigin = { project: string; service: string | null; file?: ProjectFile };

/** `size` is in bytes, and 0 for an instruction that adds no file. */
export type ImageLayer = { text: string; size: number | null };

/** `lost`: an image does not keep all that this line had. */
export type RebuiltLine = { text: string; lost: boolean };

export type FileChange = { kind: "changed" | "added" | "deleted"; path: string };

export type Neighbor = { id: string; name: string | null; address: string; aliases: string[] };

export type ContainerNetwork = {
  name: string;
  driver: string | null;
  /** `null` for a container that does not run. */
  address: string | null;
  gateway: string | null;
  aliases: string[];
  neighbors: Neighbor[];
};

export type OriginFacts = {
  compose?: ComposeOrigin;
  dockerfile?: ProjectFile;
  /** The newest first. */
  layers: ImageLayer[];
  /** Never with `dockerfile`. */
  rebuilt?: { lines: RebuiltLine[] };
  run: string;
  /** Whose quotes `run` has. */
  run_shell?: "powershell" | "posix";
  /** `null` when the engine did not say them in time. */
  changes: FileChange[] | null;
  networks: ContainerNetwork[];
  truncated: boolean;
};

export type OriginReply = { daemon: string | null; engine: string; id: string } & (
  | ({ state: "ready" } & OriginFacts)
  | { state: "no-container" | "no-engine" | "off" }
  | { state: "not-read"; failure: ReadFailure }
);

/* The reply of `engine.container.reveal` (ADR-0105 D17): the values that the detail marks. */

export type RevealedValues = {
  environment: { name: string; value: string | null }[];
  /** The words after the program. */
  arguments: string[];
  check: string[];
  check_output: string | null;
  labels: { key: string; value: string }[];
  mounts: { destination: string | null; source: string }[];
  truncated: boolean;
};

export type RevealReply = OperationReply & { values?: RevealedValues };

/* The frames of the `logs` level of the `containers` channel (ADR-0105 D13). */

export type LogLine = {
  stream: "stdout" | "stderr";
  /** The time in the text of the engine, when the channel asked for times. */
  at?: string;
  text: string;
};

/** `containers.log`. */
export type ContainersLog = { lines: LogLine[] };

export type LogEndReason = "ended" | "no-container" | "no-engine" | "engine-lost" | "off";

/** `containers.log.end`: then the daemon closes the channel. */
export type ContainersLogEnd = { reason: LogEndReason };

/* The images, the volumes and the networks: `GET /api/containers?kind=…` and
   `GET /api/containers/detail?kind=…` (ADR-0105 D9, D17, D21). */

export type ObjectKind = "images" | "volumes" | "networks";

/** A count that the engine did not give in time is absent. */
export type ListCounts = {
  images?: number;
  volumes?: number;
  networks?: number;
};

export type UsingContainer = {
  id: string;
  name: string | null;
  state: ContainerState;
  status: string | null;
};

export type NamedImage = { id: string; name: string | null };

export type EngineImage = {
  id: string;
  tags: string[];
  /** In bytes. */
  size: number | null;
  /** In seconds since the Unix epoch. */
  created: number | null;
  containers: UsingContainer[];
  /** `null` when the engine did not say which images are built on this one. */
  images: NamedImage[] | null;
};

export type EngineVolume = {
  name: string;
  driver: string;
  created: number | null;
  project: string | null;
  containers: UsingContainer[];
  /** Always `null`: `engine.volume.size` measures the sizes. */
  size: number | null;
};

export type EngineNetwork = {
  id: string;
  name: string;
  driver: string | null;
  subnets: string[];
  /** In seconds. A daemon that is too old gives neither this nor `built_in`. */
  created?: number | null;
  /** Every engine of its kind has it, and none removes it. */
  built_in?: boolean;
  project: string | null;
  containers: UsingContainer[];
};

export type ObjectLabel = { key: string; value: Masked };

export type ImageDetail = {
  id: string;
  tags: string[];
  size: number | null;
  created: number | null;
  compose: ComposeProject | null;
  layers: ImageLayer[];
  rebuilt: { lines: RebuiltLine[] } | null;
  containers: UsingContainer[];
  images: NamedImage[] | null;
  labels: ObjectLabel[];
  truncated: boolean;
};

export type VolumeMount = UsingContainer & { destination: string | null; read_only: boolean };

export type VolumeDetail = {
  name: string;
  driver: string;
  scope: string | null;
  created: number | null;
  mount_point: string | null;
  compose: ComposeProject | null;
  containers: VolumeMount[];
  labels: ObjectLabel[];
  options: ObjectLabel[];
  truncated: boolean;
};

export type NetworkMember = {
  id: string;
  name: string | null;
  state: ContainerState;
  address: string | null;
  aliases: string[];
  ports: ContainerPort[];
};

export type NetworkDetail = {
  id: string;
  name: string;
  driver: string | null;
  scope: string | null;
  created: number | null;
  internal: boolean;
  ipv6: boolean;
  subnets: string[];
  gateway: string | null;
  compose: ComposeProject | null;
  containers: NetworkMember[];
  labels: ObjectLabel[];
  truncated: boolean;
};

/** The reply names what was asked, as that of a container. */
export type ObjectDetailReply = { daemon: string | null; engine: string; id: string } & (
  | {
      state: "ready";
      image?: ImageDetail;
      volume?: VolumeDetail;
      network?: NetworkDetail;
      compose_file?: ProjectFile;
      dockerfile?: ProjectFile;
    }
  | { state: "no-object" | "no-engine" | "off" }
  | { state: "not-read"; failure: ReadFailure }
);

export type VolumeSize = { name: string; size: number };

/** The reply of `engine.volume.size`. */
export type VolumeSizesReply = DaemonReply & { sizes?: VolumeSize[]; engine_text?: string };
