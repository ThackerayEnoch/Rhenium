import type { SystemHealth } from './monitorApi';
import { capacity, duration, quantity, unavailable } from './monitorPresentation';

type Metric = readonly [label: string, value: string];

export interface HealthService {
  name: string;
  status: string;
  severity: 'success' | 'danger' | 'warn' | 'secondary' | 'info';
  metrics: Metric[];
  details?: Metric[];
  note?: string;
}

function probe(healthy: boolean | undefined) {
  if (healthy === undefined) return { status: '状态不可用', severity: 'secondary' } as const;
  return healthy
    ? ({ status: '正常', severity: 'success' } as const)
    : ({ status: '探测失败', severity: 'danger' } as const);
}

function extraNumber(value: unknown): number | undefined {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0 ? value : undefined;
}

function judgerHealth(node: SystemHealth['judgers'][number]): HealthService {
  const metrics = node.extra_metrics;
  const extra = metrics && typeof metrics === 'object' ? metrics : {};
  const sandbox = 'go_judge_reachable' in extra ? extra.go_judge_reachable : undefined;
  let status: string;
  let severity: HealthService['severity'];
  if (!node.reachable) {
    status = '进程不可达';
    severity = 'danger';
  } else if (sandbox === false) {
    status = '进程可达 · 沙箱不可达';
    severity = 'danger';
  } else if (sandbox === true) {
    status = '进程可达 · 沙箱可达';
    severity = 'success';
  } else {
    status = '进程可达 · 沙箱状态不可用';
    severity = 'warn';
  }
  return {
    name: node.name_or_host,
    status,
    severity,
    metrics: [
      ['探测耗时', quantity(node.latency_ms, 'ms')],
      ['可用沙箱名额', quantity(node.available_sandbox_permits, '个')],
      [
        '并发上限',
        quantity('max_concurrency' in extra ? extraNumber(extra.max_concurrency) : undefined, '个'),
      ],
      [
        '在途任务',
        quantity('active_tasks' in extra ? extraNumber(extra.active_tasks) : undefined, '项'),
      ],
      ['运行时长', duration('uptime_secs' in extra ? extraNumber(extra.uptime_secs) : undefined)],
    ],
    note: !node.reachable ? (node.error ?? undefined) : undefined,
  };
}

export function monitorHealth({
  postgres,
  redis,
  rabbitmq,
  storage,
  judgers,
  api,
}: SystemHealth): HealthService[] {
  return [
    ...(judgers?.length
      ? judgers.map(judgerHealth)
      : [
          {
            name: '本地判题节点',
            status: judgers ? '未配置探测' : '节点列表不可用',
            severity: 'secondary' as const,
            metrics: [],
          },
        ]),
    {
      name: 'RabbitMQ',
      ...probe(rabbitmq?.healthy),
      metrics: [
        ['死信总数', rabbitmq?.healthy ? quantity(rabbitmq.dlq_messages_total, '条') : unavailable],
      ],
      details:
        rabbitmq?.healthy && rabbitmq.queues?.length
          ? rabbitmq.queues.map((queue): Metric => [
              queue.name,
              `待取 ${quantity(queue.messages, '条')} · 消费者 ${quantity(queue.consumers, '个')}`,
            ])
          : undefined,
      note: !rabbitmq?.healthy
        ? '队列无法测量'
        : !rabbitmq.queues?.length
          ? '没有队列探测结果'
          : undefined,
    },
    {
      name: 'PostgreSQL',
      ...probe(postgres?.healthy),
      metrics: [
        ['探测耗时', quantity(postgres?.latency_ms, 'ms')],
        ['数据库连接', quantity(postgres?.total_connections, '个')],
      ],
      details: [
        ['活跃连接', quantity(postgres?.active_connections, '个')],
        ['空闲连接', quantity(postgres?.idle_connections, '个')],
        ['最大连接', quantity(postgres?.max_connections, '个')],
        ['库大小', capacity(postgres?.database_size_bytes)],
        ['累计提交事务', quantity(postgres?.xact_commit, '次')],
        ['累计回滚事务', quantity(postgres?.xact_rollback, '次')],
        [
          '缓存命中率',
          postgres?.cache_hit_ratio == null
            ? unavailable
            : `${quantity(postgres.cache_hit_ratio * 100)}%`,
        ],
      ],
      note: !postgres?.healthy ? (postgres?.error ?? undefined) : undefined,
    },
    {
      name: 'Redis',
      ...probe(redis?.healthy),
      metrics: [
        ['探测耗时', quantity(redis?.latency_ms, 'ms')],
        ['客户端连接', quantity(redis?.connected_clients, '个')],
      ],
      details: [
        ['版本', redis?.redis_version || unavailable],
        ['运行时长', duration(redis?.uptime_secs)],
        ['已用内存', capacity(redis?.used_memory_bytes)],
        [
          '内存上限',
          redis?.maxmemory_bytes === 0 ? '未配置上限' : capacity(redis?.maxmemory_bytes),
        ],
      ],
      note: !redis?.healthy ? (redis?.error ?? undefined) : undefined,
    },
    {
      name: '本地存储',
      ...probe(storage?.healthy),
      metrics: [
        ['测试点容量', storage?.healthy ? capacity(storage.testcases_bytes) : unavailable],
        ['测试点文件', storage?.healthy ? quantity(storage.testcases_files, '个') : unavailable],
        ['上传容量', storage?.healthy ? capacity(storage.uploads_bytes) : unavailable],
        ['上传文件', storage?.healthy ? quantity(storage.uploads_files, '个') : unavailable],
      ],
      note: storage?.healthy && storage.truncated ? '扫描达到上限，以上为部分统计。' : undefined,
    },
    {
      name: 'API',
      status: api ? '响应实例' : '实例数据不可用',
      severity: api ? 'info' : 'secondary',
      metrics: [
        ['运行时长', duration(api?.uptime_secs)],
        ['连接池总数', quantity(api?.db_pool_size, '个')],
        ['连接池空闲', quantity(api?.db_pool_idle, '个')],
        ['近五分钟请求', quantity(api?.metrics?.requests_5m, '次')],
        ['近五分钟 5xx', quantity(api?.metrics?.errors_5xx_5m, '次')],
        ['近五分钟超时', quantity(api?.metrics?.timeouts_5m, '次')],
      ],
      details: [
        ['累计请求', quantity(api?.metrics?.total_requests, '次')],
        ['累计 2xx', quantity(api?.metrics?.status_2xx, '次')],
        ['累计 4xx', quantity(api?.metrics?.status_4xx, '次')],
        ['累计 5xx', quantity(api?.metrics?.status_5xx, '次')],
        ['累计超时', quantity(api?.metrics?.timeouts, '次')],
      ],
    },
  ];
}
