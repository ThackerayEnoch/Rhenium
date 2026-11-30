/*M!999999\- enable the sandbox mode */ 
-- MariaDB dump 10.19  Distrib 10.11.14-MariaDB, for debian-linux-gnu (x86_64)
--
-- Host: localhost    Database: online_judge
-- ------------------------------------------------------
-- Server version	10.11.14-MariaDB-ubu2204-log

/*!40101 SET @OLD_CHARACTER_SET_CLIENT=@@CHARACTER_SET_CLIENT */;
/*!40101 SET @OLD_CHARACTER_SET_RESULTS=@@CHARACTER_SET_RESULTS */;
/*!40101 SET @OLD_COLLATION_CONNECTION=@@COLLATION_CONNECTION */;
/*!40101 SET NAMES utf8mb4 */;
/*!40103 SET @OLD_TIME_ZONE=@@TIME_ZONE */;
/*!40103 SET TIME_ZONE='+00:00' */;
/*!40014 SET @OLD_UNIQUE_CHECKS=@@UNIQUE_CHECKS, UNIQUE_CHECKS=0 */;
/*!40014 SET @OLD_FOREIGN_KEY_CHECKS=@@FOREIGN_KEY_CHECKS, FOREIGN_KEY_CHECKS=0 */;
/*!40101 SET @OLD_SQL_MODE=@@SQL_MODE, SQL_MODE='NO_AUTO_VALUE_ON_ZERO' */;
/*!40111 SET @OLD_SQL_NOTES=@@SQL_NOTES, SQL_NOTES=0 */;

--
-- Table structure for table `comments`
--

DROP TABLE IF EXISTS `comments`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `comments` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `issue_id` bigint(20) NOT NULL,
  `user_id` bigint(20) NOT NULL,
  `content` text NOT NULL,
  `create_time` datetime NOT NULL DEFAULT current_timestamp(),
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  PRIMARY KEY (`id`) USING BTREE,
  KEY `idx_issue` (`issue_id`) USING BTREE,
  KEY `idx_user` (`user_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=13 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `contest`
--

DROP TABLE IF EXISTS `contest`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `contest` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `uid` bigint(20) unsigned NOT NULL COMMENT '创建者id',
  `title` char(128) NOT NULL COMMENT '比赛标题',
  `type` int(11) NOT NULL DEFAULT 0 COMMENT '判题类型，0ACM、1OI',
  `contest_type` int(11) NOT NULL DEFAULT 0 COMMENT '这个题目合集类型，0homework、1普通考试、2比赛',
  `source` int(11) DEFAULT 0 COMMENT '比赛来源，原创为0，克隆赛为比赛id',
  `is_hide_admin_user` tinyint(1) NOT NULL DEFAULT 1 COMMENT '排行榜是否隐藏创建人和合作者用户',
  `description` longtext DEFAULT NULL COMMENT '描述',
  `auth` int(11) NOT NULL DEFAULT 0 COMMENT '0为公开赛，1为私有赛，2为保护赛（有密码）。',
  `password` char(64) DEFAULT NULL COMMENT '比赛密码',
  `start_time` datetime NOT NULL COMMENT '开始时间',
  `end_time` datetime NOT NULL COMMENT '结束时间',
  `seal_rank` tinyint(1) DEFAULT 0 COMMENT '是否开启封榜',
  `seal_rank_time` datetime DEFAULT NULL COMMENT ' 	封榜起始时间，一直到比赛结束，不刷新榜单。',
  `status` int(11) NOT NULL DEFAULT -1 COMMENT '-1为未开始，0为进行中，1为已结束',
  `visible` tinyint(1) NOT NULL DEFAULT 1 COMMENT '是否可见',
  `duplicate_check` tinyint(1) DEFAULT 0 COMMENT '是否查重',
  `open_account_limit` tinyint(1) DEFAULT 0 COMMENT '是否开启账号限制',
  `auto_real_rank` tinyint(1) DEFAULT 0 COMMENT '比赛结束是否自动解除封榜,自动转换成真实榜单',
  `is_group` tinyint(1) DEFAULT NULL COMMENT '是否为班级内',
  `open_case_result` tinyint(1) DEFAULT 0 COMMENT '是否测试点判题情况查看',
  `code_share` tinyint(1) DEFAULT 0 COMMENT '是否允许查看别人代码',
  `group_id` bigint(20) DEFAULT NULL,
  `create_time` datetime NOT NULL,
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  `old_id` int(11) DEFAULT NULL COMMENT '济带OJ旧contest_id,便于导入数据的，不用管',
  PRIMARY KEY (`id`) USING BTREE,
  KEY `idx_old_id` (`old_id`) USING BTREE,
  KEY `idx_end_time` (`end_time`) USING BTREE,
  KEY `idx_uid` (`uid`) USING BTREE,
  FULLTEXT KEY `full_title` (`title`)
) ENGINE=InnoDB AUTO_INCREMENT=2289 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `contest_clarification`
--

DROP TABLE IF EXISTS `contest_clarification`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `contest_clarification` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT,
  `parent_id` bigint(20) DEFAULT NULL,
  `contest_id` bigint(20) NOT NULL,
  `user_id` bigint(20) NOT NULL,
  `nickname` varchar(32) NOT NULL,
  `is_from_admin` tinyint(1) NOT NULL DEFAULT 0,
  `is_read` tinyint(1) NOT NULL DEFAULT 0,
  `content` text NOT NULL,
  `create_time` datetime NOT NULL DEFAULT '0000-00-00 00:00:00',
  PRIMARY KEY (`id`),
  KEY `idx_contest` (`contest_id`),
  KEY `idx_c_u` (`contest_id`,`user_id`),
  KEY `idx_c_u_a` (`parent_id`,`contest_id`,`is_from_admin`)
) ENGINE=InnoDB AUTO_INCREMENT=28 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `contest_collaborator`
--

DROP TABLE IF EXISTS `contest_collaborator`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `contest_collaborator` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `contest_id` bigint(20) NOT NULL COMMENT '作业ID',
  `user_id` bigint(20) NOT NULL COMMENT '用户ID',
  `create_time` datetime NOT NULL,
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_contest_user` (`contest_id`,`user_id`) USING BTREE,
  KEY `idx_contest` (`contest_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=8 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `contest_group`
--

DROP TABLE IF EXISTS `contest_group`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `contest_group` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `contest_id` bigint(20) NOT NULL,
  `group_id` bigint(20) NOT NULL,
  `create_time` datetime NOT NULL,
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_contest_group` (`contest_id`,`group_id`) USING BTREE,
  KEY `idx_contest` (`contest_id`) USING BTREE,
  KEY `idx_group` (`group_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `contest_language`
--

DROP TABLE IF EXISTS `contest_language`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `contest_language` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT COMMENT '记录id',
  `contest_id` bigint(20) NOT NULL,
  `language_id` bigint(20) NOT NULL,
  `create_time` datetime DEFAULT NULL,
  `update_time` datetime DEFAULT NULL,
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_cl` (`contest_id`,`language_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=15987 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `contest_notifications`
--

DROP TABLE IF EXISTS `contest_notifications`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `contest_notifications` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT,
  `user_id` bigint(20) NOT NULL,
  `nickname` varchar(32) DEFAULT NULL,
  `contest_id` bigint(20) NOT NULL,
  `title` varchar(255) NOT NULL,
  `content` text NOT NULL,
  `create_time` datetime NOT NULL DEFAULT '0000-00-00 00:00:00' ON UPDATE current_timestamp(),
  PRIMARY KEY (`id`),
  KEY `idx_contest` (`contest_id`)
) ENGINE=InnoDB AUTO_INCREMENT=27 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `contest_problem`
--

DROP TABLE IF EXISTS `contest_problem`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `contest_problem` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT COMMENT '主键',
  `display_id` int(11) NOT NULL COMMENT '该题目在比赛中的顺序id',
  `contest_id` bigint(20) unsigned NOT NULL COMMENT '比赛id',
  `problem_id` bigint(20) unsigned NOT NULL COMMENT '题目id',
  `create_time` datetime DEFAULT current_timestamp(),
  `update_time` datetime DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_display_id` (`display_id`,`contest_id`,`problem_id`) USING BTREE,
  UNIQUE KEY `uk_cp` (`contest_id`,`problem_id`) USING BTREE,
  KEY `idx_contest_id` (`contest_id`) USING BTREE,
  KEY `idx_problem_id` (`problem_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=13180 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `contest_record`
--

DROP TABLE IF EXISTS `contest_record`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `contest_record` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `contest_id` bigint(20) NOT NULL COMMENT '比赛id',
  `user_id` bigint(20) NOT NULL COMMENT '用户id',
  `problem_id` bigint(20) NOT NULL COMMENT '题目id',
  `cpid` int(11) DEFAULT NULL COMMENT '比赛中题目id',
  `nickname` char(64) NOT NULL COMMENT '用户昵称',
  `submit_id` int(11) NOT NULL COMMENT '提交id，用于可重判',
  `display_id` char(64) DEFAULT NULL COMMENT '比赛展示的id',
  `status` int(11) NOT NULL DEFAULT 0 COMMENT '提交结果，0表示未已AC通过不罚时，1表示AC通过，-1为未AC通过算罚时',
  `submit_time` datetime NOT NULL COMMENT '具体提交时间',
  `time` int(11) DEFAULT 0,
  `score` int(11) DEFAULT 0 COMMENT 'OI比赛得分',
  `use_time` int(11) DEFAULT NULL COMMENT '提交的程序运行耗时',
  `checked` tinyint(1) DEFAULT 0 COMMENT 'AC是否已校验',
  `create_time` datetime NOT NULL,
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  PRIMARY KEY (`id`) USING BTREE,
  KEY `idx_contest_id` (`contest_id`) USING BTREE,
  KEY `idx_user_id` (`user_id`) USING BTREE,
  KEY `idx_problem_id` (`problem_id`) USING BTREE,
  KEY `idx_c_u_p_s` (`contest_id`,`user_id`,`problem_id`,`status`) USING BTREE,
  KEY `idx_cr_main` (`contest_id`,`status`) USING BTREE,
  KEY `idx_submit_id` (`submit_id`) USING BTREE,
  KEY `idx_contest_user_status` (`contest_id`,`user_id`,`status`) USING BTREE,
  KEY `idx_contest_user` (`contest_id`,`user_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=1013087 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `contest_solved_problem`
--

DROP TABLE IF EXISTS `contest_solved_problem`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `contest_solved_problem` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `contest_id` bigint(20) NOT NULL COMMENT '比赛ID',
  `problem_id` bigint(20) NOT NULL COMMENT '题目ID',
  `solved` int(11) DEFAULT 0 COMMENT '解决数量',
  `total` int(11) DEFAULT 0 COMMENT '总提交 ',
  `create_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_contest_problem` (`contest_id`,`problem_id`) USING BTREE,
  KEY `idx_contest` (`contest_id`) USING BTREE,
  KEY `idx_problem` (`problem_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=44154 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `contest_user`
--

DROP TABLE IF EXISTS `contest_user`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `contest_user` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT COMMENT '记录id',
  `contest_id` bigint(20) DEFAULT NULL COMMENT '比赛id',
  `user_id` bigint(20) DEFAULT NULL COMMENT '用户id',
  `create_time` datetime NOT NULL,
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_cu` (`contest_id`,`user_id`) USING BTREE,
  KEY `idx_contest_id` (`contest_id`) USING BTREE,
  KEY `idx_user_id` (`user_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=180820 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `group`
--

DROP TABLE IF EXISTS `group`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `group` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT COMMENT '记录id',
  `name` varchar(32) NOT NULL COMMENT '班级名',
  `description` varchar(64) DEFAULT NULL COMMENT '班级描述',
  `password` varchar(32) DEFAULT NULL COMMENT '保护模式密码',
  `auth` int(11) NOT NULL DEFAULT 0 COMMENT '班级分类，0公开 1私有 2保护',
  `creator` bigint(20) NOT NULL COMMENT '创建人id',
  `status` tinyint(4) DEFAULT 1 COMMENT '是否启用',
  `start_time` datetime DEFAULT NULL COMMENT '启用时间',
  `end_time` datetime DEFAULT NULL COMMENT '失效时间，即到时间班级转化为禁用表示课程已结束的班级',
  `create_time` datetime DEFAULT NULL COMMENT '创建时间',
  `update_time` datetime DEFAULT NULL ON UPDATE current_timestamp() COMMENT '更新时间',
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_name` (`name`) USING BTREE,
  KEY `idx_creator` (`creator`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=2 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `group_user`
--

DROP TABLE IF EXISTS `group_user`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `group_user` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT COMMENT '记录id',
  `user_id` bigint(20) NOT NULL COMMENT '用户id',
  `group_id` bigint(20) NOT NULL COMMENT '班级id',
  `create_time` datetime DEFAULT NULL,
  `update_time` datetime DEFAULT NULL,
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_user_group` (`user_id`,`group_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=5 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `issue_label`
--

DROP TABLE IF EXISTS `issue_label`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `issue_label` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `issue_id` bigint(20) NOT NULL,
  `label_id` bigint(20) NOT NULL,
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_issue_label` (`issue_id`,`label_id`) USING BTREE,
  KEY `idx_issue_id` (`issue_id`) USING BTREE,
  KEY `idx_label_id` (`label_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=11 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `issues`
--

DROP TABLE IF EXISTS `issues`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `issues` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT COMMENT '记录ID',
  `user_id` bigint(20) DEFAULT NULL COMMENT '用户ID',
  `title` varchar(64) NOT NULL COMMENT '标题',
  `description` text DEFAULT NULL COMMENT '描述',
  `status` int(11) NOT NULL DEFAULT 0 COMMENT '状态',
  `visible` tinyint(1) NOT NULL DEFAULT 1 COMMENT '是否可见',
  `priority` int(11) NOT NULL DEFAULT 0 COMMENT '优先级',
  `create_time` datetime NOT NULL DEFAULT current_timestamp() COMMENT '创建时间',
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp() COMMENT '更新时间',
  PRIMARY KEY (`id`) USING BTREE,
  KEY `idx_user` (`user_id`) USING BTREE,
  KEY `idx_status` (`status`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=4 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `judge`
--

DROP TABLE IF EXISTS `judge`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `judge` (
  `submit_id` int(11) NOT NULL AUTO_INCREMENT,
  `display_pid` char(16) NOT NULL COMMENT '题目展示id',
  `p_id` bigint(20) NOT NULL COMMENT '题目id',
  `u_id` bigint(20) NOT NULL COMMENT '用户id',
  `cid` bigint(20) NOT NULL DEFAULT 0 COMMENT '题目来源的比赛id，默认0',
  `cpid` int(11) DEFAULT 0 COMMENT '比赛中 题目id',
  `nickname` char(64) NOT NULL COMMENT '用户昵称',
  `status` int(11) NOT NULL COMMENT '判题结果',
  `share` tinyint(1) NOT NULL DEFAULT 0 COMMENT '是否分享',
  `error_message` mediumtext DEFAULT NULL COMMENT '编译错误或提醒',
  `time` int(11) NOT NULL COMMENT '运行时间',
  `memory` int(11) NOT NULL COMMENT '所耗内存',
  `length` int(11) NOT NULL COMMENT '代码长度',
  `code` mediumtext NOT NULL COMMENT '代码',
  `language` char(16) NOT NULL COMMENT '代码语言',
  `judger` char(64) NOT NULL DEFAULT '127.0.0.1' COMMENT '判题机ip',
  `ip` char(64) NOT NULL COMMENT '提交者ip',
  `oi_rank_score` int(11) DEFAULT NULL COMMENT 'oi排行榜得分',
  `score` int(11) DEFAULT NULL COMMENT 'IO判题则不为空',
  `gid` bigint(20) unsigned DEFAULT NULL COMMENT '团队id，不为团队内提交则为null',
  `vjudge_submit_id` bigint(20) unsigned DEFAULT NULL COMMENT 'vjudge判题在其它oj的提交id',
  `vjudge_username` varchar(255) DEFAULT NULL COMMENT 'vjudge判题在其它oj的提交用户名',
  `vjudge_password` varchar(255) DEFAULT NULL COMMENT 'vjudge判题在其它oj的提交账号密码',
  `is_manual` tinyint(1) DEFAULT 0 COMMENT '是否为人工评测',
  `create_time` datetime NOT NULL COMMENT '提交时间',
  `update_time` datetime NOT NULL COMMENT '修改时间',
  PRIMARY KEY (`submit_id`) USING BTREE,
  KEY `idx_uid` (`u_id`) USING BTREE,
  KEY `idx_pid` (`p_id`) USING BTREE,
  KEY `idx_ct` (`create_time`) USING BTREE,
  KEY `idx_cid` (`cid`) USING BTREE,
  KEY `idx_status` (`status`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=1025770 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `judge_case`
--

DROP TABLE IF EXISTS `judge_case`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `judge_case` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT COMMENT '记录ID',
  `submit_id` bigint(20) unsigned NOT NULL COMMENT '提交id',
  `problem_id` bigint(20) unsigned NOT NULL COMMENT '题目id',
  `user_id` bigint(20) unsigned NOT NULL COMMENT '用户id',
  `status` int(11) NOT NULL COMMENT '单个样例测评结果',
  `case_id` bigint(20) unsigned NOT NULL COMMENT '测试样例id',
  `time` int(11) NOT NULL COMMENT '运行时间',
  `memory` int(11) NOT NULL COMMENT '运行内存',
  `mode` varchar(255) DEFAULT 'default' COMMENT 'default,subtask_lowest,subtask_average',
  `seq` int(11) DEFAULT NULL COMMENT '排序',
  `group_num` int(11) DEFAULT NULL COMMENT 'subtask分组的组号',
  `score` int(11) DEFAULT NULL COMMENT 'IO得分',
  `input_data` char(64) NOT NULL COMMENT '样例输入的文件名',
  `output_data` char(64) NOT NULL COMMENT '样例输出的文件名',
  `user_output` text DEFAULT NULL COMMENT '暂时用做信息提示',
  `create_time` datetime NOT NULL COMMENT '创建时间',
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp() COMMENT '修改时间',
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_submit_case` (`submit_id`,`case_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=178361 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `judge_server`
--

DROP TABLE IF EXISTS `judge_server`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `judge_server` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `name` char(64) NOT NULL COMMENT '判题机名字',
  `ip` char(64) NOT NULL COMMENT '判题机IP',
  `port` int(11) NOT NULL COMMENT '判题机端口',
  `url` char(64) NOT NULL COMMENT 'ip:port',
  `cpu_core` int(11) DEFAULT NULL COMMENT '判题机所在服务器cpu核心数',
  `task_number` int(11) DEFAULT 0 COMMENT '当前判题数',
  `max_task_number` int(11) DEFAULT NULL COMMENT '判题并发最大数',
  `status` int(11) DEFAULT 0 COMMENT '0可以，1不可用',
  `version` int(11) DEFAULT 1 COMMENT '版本控制',
  `is_remote` tinyint(4) DEFAULT 0 COMMENT '是否为远程判题vj',
  `cf_submittable` tinyint(4) DEFAULT 0 COMMENT '当前机器是否可提交cf，控制机器一次只能一账号交题',
  `create_time` datetime DEFAULT NULL COMMENT '创建时间',
  `update_time` datetime DEFAULT NULL ON UPDATE current_timestamp() COMMENT '更新时间',
  PRIMARY KEY (`id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=51 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `labels`
--

DROP TABLE IF EXISTS `labels`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `labels` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `name` varchar(64) NOT NULL COMMENT '标签名',
  `color` varchar(7) DEFAULT NULL COMMENT '16进制颜色',
  `status` tinyint(1) NOT NULL DEFAULT 1,
  `description` varchar(255) DEFAULT NULL COMMENT '描述',
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `name` (`name`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=1067 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `language`
--

DROP TABLE IF EXISTS `language`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `language` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT COMMENT '主键',
  `content_type` varchar(255) DEFAULT NULL COMMENT '语言类型',
  `description` varchar(255) DEFAULT NULL COMMENT '语言描述',
  `name` varchar(255) DEFAULT NULL COMMENT '语言名字',
  `compile_command` mediumtext DEFAULT NULL COMMENT '编译指令',
  `template` longtext DEFAULT NULL COMMENT '模板',
  `code_template` longtext DEFAULT NULL COMMENT '语言默认代码模板',
  `is_spj` tinyint(1) DEFAULT 0 COMMENT '是否可作为特殊判题的一种语言',
  `oj` varchar(255) DEFAULT NULL COMMENT '该语言属于哪个oj，自身oj用ME',
  `seq` int(11) DEFAULT 0 COMMENT '语言排序',
  `gmt_create` datetime DEFAULT current_timestamp(),
  `gmt_modified` datetime DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  PRIMARY KEY (`id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=62 DEFAULT CHARSET=utf8mb3 COLLATE=utf8mb3_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `log_db_metrics`
--

DROP TABLE IF EXISTS `log_db_metrics`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `log_db_metrics` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `node_name` varchar(64) NOT NULL COMMENT '节点名称',
  `role` int(11) NOT NULL COMMENT '节点角色',
  `queries` bigint(20) NOT NULL COMMENT 'QPS',
  `latency` int(11) DEFAULT NULL COMMENT '延迟',
  `in_sync` tinyint(4) DEFAULT NULL COMMENT '是否同步',
  `create_time` datetime NOT NULL,
  PRIMARY KEY (`id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=19391684 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `log_error`
--

DROP TABLE IF EXISTS `log_error`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `log_error` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT,
  `timestamp` timestamp NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp() COMMENT '错误发生时间',
  `error_level` varchar(16) NOT NULL COMMENT '错误等级，ERROR WARNING',
  `exception_class` varchar(255) DEFAULT NULL COMMENT '错误类名',
  `error_message` mediumtext DEFAULT NULL COMMENT '错误消息',
  `request_uri` varchar(255) DEFAULT NULL COMMENT '请求url',
  `http_method` varchar(10) DEFAULT NULL COMMENT 'http请求方法',
  `client_ip` varchar(100) NOT NULL COMMENT '请求ip',
  PRIMARY KEY (`id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=15119 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `login_log`
--

DROP TABLE IF EXISTS `login_log`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `login_log` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT COMMENT '记录id',
  `user_id` bigint(20) unsigned DEFAULT NULL COMMENT '用户id',
  `username` varchar(64) NOT NULL COMMENT '用户名',
  `ip` varchar(46) NOT NULL COMMENT '访问ip',
  `login_status` tinyint(4) NOT NULL COMMENT '是否登录成功',
  `failure_reason` varchar(255) DEFAULT NULL COMMENT '登录失败原因',
  `user_agent` text DEFAULT NULL COMMENT '用户访问浏览器参数',
  `login_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp() COMMENT '创建时间',
  PRIMARY KEY (`id`) USING BTREE,
  KEY `idx_uid` (`user_id`) USING BTREE,
  KEY `idx_ip` (`ip`) USING BTREE,
  KEY `idx_time` (`login_time`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=27483 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `mail_message`
--

DROP TABLE IF EXISTS `mail_message`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `mail_message` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `parent_id` bigint(20) DEFAULT NULL COMMENT '顶级父消息',
  `user_id` bigint(20) NOT NULL DEFAULT 0 COMMENT '发送人 0表示系统',
  `receiver` bigint(20) NOT NULL COMMENT '接收人',
  `subject` varchar(255) NOT NULL COMMENT '主题',
  `content` text NOT NULL COMMENT '内容',
  `type` enum('NOTIFICATION','EMAIL') NOT NULL DEFAULT 'NOTIFICATION' COMMENT '类型',
  `status` enum('PENDING','SENT','FAILED') NOT NULL DEFAULT 'PENDING' COMMENT '状态',
  `priority` int(11) NOT NULL DEFAULT 0 COMMENT '优先级，递增',
  `is_read` tinyint(1) NOT NULL DEFAULT 0 COMMENT '是否已读',
  `create_time` datetime NOT NULL COMMENT '创建时间',
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp() COMMENT '更新时间',
  PRIMARY KEY (`id`) USING BTREE,
  KEY `idx_uid` (`user_id`) USING BTREE,
  KEY `idx_uid_status` (`user_id`,`status`) USING BTREE,
  KEY `idx_receiver` (`receiver`) USING BTREE,
  KEY `idx_receiver_status` (`receiver`,`status`) USING BTREE,
  KEY `idx_parent` (`parent_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=33 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `notices`
--

DROP TABLE IF EXISTS `notices`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `notices` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `title` varchar(128) NOT NULL COMMENT '标题',
  `content` mediumtext NOT NULL COMMENT '内容',
  `author_id` bigint(20) NOT NULL COMMENT '作者',
  `visible` tinyint(1) NOT NULL DEFAULT 1 COMMENT '是否可见',
  `update_user_id` bigint(20) DEFAULT NULL COMMENT '上次更新用户',
  `create_time` datetime NOT NULL COMMENT '创建时间',
  `update_time` datetime NOT NULL COMMENT '更新时间',
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_title` (`title`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=3 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `operation_log`
--

DROP TABLE IF EXISTS `operation_log`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `operation_log` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT COMMENT '记录ID',
  `type` varchar(50) NOT NULL COMMENT '操作类型',
  `content` text DEFAULT NULL COMMENT '内容',
  `user_id` bigint(20) NOT NULL COMMENT '操作人',
  `name` varchar(100) DEFAULT NULL COMMENT '操作标题',
  `operation_time` datetime NOT NULL DEFAULT current_timestamp() COMMENT '操作时间',
  `target_id` bigint(20) DEFAULT NULL COMMENT '目标ID',
  `target_type` varchar(50) DEFAULT NULL COMMENT '目标类型',
  `ip_address` varchar(256) DEFAULT NULL COMMENT '操作人登录IP地址',
  `status` tinyint(1) DEFAULT 1 COMMENT '本次请求状态',
  `remark` varchar(255) DEFAULT NULL COMMENT '备注',
  `create_time` datetime NOT NULL DEFAULT current_timestamp() COMMENT '创建时间',
  `update_time` datetime DEFAULT NULL ON UPDATE current_timestamp() COMMENT '更新时间',
  PRIMARY KEY (`id`) USING BTREE,
  KEY `idx_operation_time` (`operation_time`) USING BTREE,
  KEY `idx_operator_id` (`user_id`) USING BTREE,
  KEY `idx_target` (`target_id`,`target_type`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=1131 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `perm`
--

DROP TABLE IF EXISTS `perm`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `perm` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT COMMENT '记录id',
  `name` char(64) NOT NULL COMMENT '权限名',
  `description` char(128) DEFAULT NULL COMMENT '权限介绍',
  `perm` char(64) DEFAULT NULL COMMENT '单个权限字符串',
  `type` enum('MENU','API') NOT NULL DEFAULT 'API' COMMENT '权限类型，MENU是菜单项，API是API权限',
  `parent_id` bigint(20) DEFAULT NULL COMMENT '父级菜单',
  `status` tinyint(4) NOT NULL COMMENT '0不可用，1可用',
  `create_time` datetime DEFAULT NULL COMMENT '创建时间',
  `update_time` datetime DEFAULT NULL ON UPDATE current_timestamp() COMMENT '更新时间',
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_name` (`name`) USING BTREE,
  UNIQUE KEY `uk_perm` (`perm`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=165 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `problem`
--

DROP TABLE IF EXISTS `problem`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `problem` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `display_id` char(32) DEFAULT NULL COMMENT '题目展示id',
  `judge_mode` char(16) NOT NULL DEFAULT 'default' COMMENT '默认为default、其他值有spj、interactive',
  `title` varchar(128) NOT NULL COMMENT '题目标题',
  `type` int(11) NOT NULL DEFAULT 0 COMMENT '题目类型 0为ACM,1为OI',
  `time_limit` int(11) NOT NULL DEFAULT 1000 COMMENT '时间限制(ms)，默认为c/c++限制,其它语言为2倍',
  `memory_limit` int(11) NOT NULL DEFAULT 512 COMMENT '空间限制(mB)，默认为c/c++限制,其它语言为2倍',
  `stack_limit` int(11) NOT NULL DEFAULT 128 COMMENT '栈限制(mb)，默认为128',
  `description` mediumtext DEFAULT NULL COMMENT '内容描述',
  `input` mediumtext DEFAULT NULL COMMENT '输入描述',
  `output` mediumtext DEFAULT NULL COMMENT '输出描述',
  `input_examples` mediumtext DEFAULT NULL COMMENT '题面输入样例，不纳入评测数据',
  `output_examples` mediumtext DEFAULT NULL COMMENT '题面输出样例，不纳入评测数据',
  `source` int(11) NOT NULL DEFAULT 0 COMMENT '题目来源（比赛id），默认为旧OJ(0)新OJ(1),可能为爬虫vj',
  `difficulty` int(11) NOT NULL DEFAULT 0 COMMENT '题目难度，0简单，1中等，2困难',
  `hint` mediumtext DEFAULT NULL COMMENT '备注 提醒',
  `auth` int(11) NOT NULL DEFAULT 1 COMMENT '默认为1公开，2为私有。',
  `io_score` int(11) NOT NULL DEFAULT 100 COMMENT '当该题目为io题目时的分数 默认为100',
  `code_share` tinyint(1) NOT NULL DEFAULT 0 COMMENT '该题目对应的相关提交代码，用户是否可用分享',
  `spj_code` mediumtext DEFAULT NULL COMMENT '特判或交互程序代码',
  `spj_language` char(16) DEFAULT NULL COMMENT '特判或交互程序的语言',
  `user_extra_file` varchar(255) DEFAULT NULL COMMENT '选手程序的额外文件 json key：文件名 value：文件内容',
  `judge_extra_file` varchar(255) DEFAULT NULL COMMENT '特判或交互程序的额外文件 json key：文件名 value：文件内容',
  `judge_case_mode` varchar(255) DEFAULT 'default' COMMENT '题目样例评测模式,default,subtask_lowest,subtask_average',
  `is_remove_end_blank` tinyint(1) NOT NULL DEFAULT 1 COMMENT '是否默认去除用户代码的文末空格',
  `open_case_result` tinyint(1) NOT NULL DEFAULT 0 COMMENT '是否默认开启该题目的测试样例结果查看',
  `case_version` varchar(32) NOT NULL DEFAULT '1.0.0' COMMENT '题目测试数据的版本号',
  `is_upload_case` tinyint(1) NOT NULL DEFAULT 0 COMMENT '是否是上传zip评测数据的',
  `modified_user` int(11) NOT NULL DEFAULT 1 COMMENT '最新修改题目的用户(uid)',
  `is_group` tinyint(1) DEFAULT 0,
  `gid` bigint(20) unsigned DEFAULT NULL,
  `is_file_io` tinyint(1) DEFAULT 0 COMMENT '是否是file io自定义输入输出文件模式',
  `io_read_file_name` varchar(255) DEFAULT NULL COMMENT '题目指定的file io输入文件的名称',
  `io_write_file_name` varchar(255) DEFAULT NULL COMMENT '题目指定的file io输出文件的名称',
  `is_remote` tinyint(1) NOT NULL DEFAULT 0 COMMENT '是否是远程题目',
  `created_user` int(11) NOT NULL DEFAULT 1 COMMENT '题目创建人的uid',
  `create_time` datetime NOT NULL COMMENT '创建时间',
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp() COMMENT ' 	修改时间',
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_problem_id` (`display_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=2617 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `problem_case`
--

DROP TABLE IF EXISTS `problem_case`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `problem_case` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT,
  `pid` bigint(20) unsigned NOT NULL COMMENT '题目id',
  `input` char(64) NOT NULL COMMENT '测试样例的输入文件',
  `output` char(64) NOT NULL COMMENT '测试样例的输出文件',
  `score` int(11) DEFAULT 0 COMMENT '该样例的OI得分',
  `group_num` int(11) DEFAULT 1 COMMENT 'subtask分组',
  `status` tinyint(4) DEFAULT 0 COMMENT '0可用，1不可用',
  `create_time` datetime NOT NULL COMMENT '创建时间',
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  PRIMARY KEY (`id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=18154 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `problem_language`
--

DROP TABLE IF EXISTS `problem_language`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `problem_language` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `pid` bigint(20) unsigned NOT NULL,
  `lid` bigint(20) unsigned NOT NULL,
  `create_time` datetime DEFAULT current_timestamp(),
  `update_time` datetime DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_pid_lid` (`pid`,`lid`) USING BTREE,
  KEY `pid` (`pid`) USING BTREE,
  KEY `lid` (`lid`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=11584 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `problem_statistics`
--

DROP TABLE IF EXISTS `problem_statistics`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `problem_statistics` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT COMMENT '记录id',
  `problem_id` bigint(20) NOT NULL COMMENT '题目id',
  `submission_count` int(11) NOT NULL DEFAULT 0 COMMENT '总提交数',
  `ac_count` int(11) NOT NULL DEFAULT 0 COMMENT 'AC数量',
  `wa_count` int(11) NOT NULL DEFAULT 0 COMMENT 'WA数量',
  `tle_count` int(11) NOT NULL DEFAULT 0 COMMENT 'TLE数量',
  `mle_count` int(11) NOT NULL DEFAULT 0 COMMENT 'MLE数量',
  `re_count` int(11) NOT NULL DEFAULT 0 COMMENT 'RE数量',
  `ce_count` int(11) NOT NULL DEFAULT 0 COMMENT 'CE数量',
  `other_count` int(11) NOT NULL DEFAULT 0 COMMENT '其他状态数量',
  `oi_submission_count` int(10) unsigned NOT NULL DEFAULT 0 COMMENT 'OI模式提交次数',
  `oi_average_score` float unsigned NOT NULL DEFAULT 0 COMMENT 'OI模式平均得分',
  `version` int(11) NOT NULL DEFAULT 0 COMMENT '版本号',
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp() COMMENT '上次更新时间',
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_problem_id` (`problem_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=40231 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `problem_tag`
--

DROP TABLE IF EXISTS `problem_tag`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `problem_tag` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `problem_id` bigint(20) NOT NULL COMMENT '题目id',
  `label_id` bigint(20) NOT NULL COMMENT '标签id',
  `create_time` datetime DEFAULT NULL ON UPDATE current_timestamp() COMMENT '创建时间',
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_p_l` (`problem_id`,`label_id`) USING BTREE,
  KEY `idx_problem` (`problem_id`) USING BTREE,
  KEY `idx_tag` (`label_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=232 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `remote_judge_account`
--

DROP TABLE IF EXISTS `remote_judge_account`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `remote_judge_account` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `oj` char(64) NOT NULL COMMENT 'vjudge交题的oj名字',
  `username` char(64) NOT NULL COMMENT 'vjudge登录的账号',
  `password` char(255) NOT NULL COMMENT 'vjudge登录的密码',
  `status` tinyint(1) NOT NULL DEFAULT 1 COMMENT '1可用，0不可用(判题中)',
  `is_valid` tinyint(1) NOT NULL DEFAULT 1 COMMENT '是否有效',
  `is_private` tinyint(1) NOT NULL COMMENT '是否是私有账号',
  `creator` bigint(20) NOT NULL COMMENT '添加人',
  `create_time` datetime NOT NULL COMMENT '创建时间',
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp() COMMENT '更新时间',
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_u_o` (`oj`,`username`) USING BTREE,
  KEY `idx_oj_s_v` (`oj`,`status`,`is_valid`) USING BTREE,
  KEY `idx_o_u_s_v._Pp` (`oj`,`username`,`is_valid`,`is_private`,`status`) USING BTREE,
  KEY `idx_c` (`creator`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=5 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `role`
--

DROP TABLE IF EXISTS `role`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `role` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT COMMENT '记录id',
  `role` char(64) NOT NULL COMMENT '角色名',
  `code` char(64) NOT NULL COMMENT '角色编码',
  `description` char(255) DEFAULT NULL COMMENT '描述',
  `status` tinyint(4) NOT NULL DEFAULT 1 COMMENT '是否可用 0不可用 1可用',
  `create_time` datetime NOT NULL COMMENT '创建时间',
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp() COMMENT '更新时间',
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_role` (`role`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=8 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `role_perm`
--

DROP TABLE IF EXISTS `role_perm`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `role_perm` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT COMMENT '记录id',
  `role_id` bigint(20) unsigned NOT NULL COMMENT '角色id',
  `perm_id` bigint(20) unsigned NOT NULL COMMENT '权限id',
  `create_time` datetime NOT NULL COMMENT '创建时间',
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp() COMMENT '更新时间',
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_role_id_perm_id` (`role_id`,`perm_id`) USING BTREE,
  KEY `idx_role_id` (`role_id`) USING BTREE,
  KEY `idx_perm_id` (`perm_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=708 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `user_info`
--

DROP TABLE IF EXISTS `user_info`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `user_info` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `username` char(64) NOT NULL COMMENT '用户名',
  `password` char(255) NOT NULL COMMENT '密码',
  `nickname` char(64) NOT NULL COMMENT '昵称',
  `school` char(32) DEFAULT NULL COMMENT '学校',
  `course` char(32) DEFAULT NULL COMMENT '专业',
  `number` char(32) NOT NULL COMMENT '学号',
  `realname` char(64) DEFAULT NULL COMMENT '真实姓名',
  `email` char(128) DEFAULT NULL COMMENT '邮箱',
  `avatar` char(255) DEFAULT NULL COMMENT '头像地址',
  `signature` longtext DEFAULT NULL COMMENT '个性签名',
  `title_name` char(32) DEFAULT NULL COMMENT '头衔、称号',
  `title_color` char(32) DEFAULT NULL COMMENT '头衔、称号的颜色',
  `is_logged_in` tinyint(1) NOT NULL DEFAULT 0 COMMENT '是否登录过',
  `status` tinyint(1) NOT NULL DEFAULT 0 COMMENT '0可用，1不可用',
  `expire_time` datetime DEFAULT NULL COMMENT '过期时间',
  `create_time` datetime NOT NULL DEFAULT current_timestamp() COMMENT '创建时间',
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp() COMMENT '修改时间',
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_username` (`username`) USING BTREE,
  UNIQUE KEY `uk_number` (`number`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=29172 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `user_ip_strategy`
--

DROP TABLE IF EXISTS `user_ip_strategy`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `user_ip_strategy` (
  `user_id` bigint(20) NOT NULL COMMENT '用户ID',
  `ipv4_mode` enum('ALLOW_ALL','DENY_ALL','WHITELIST') NOT NULL DEFAULT 'ALLOW_ALL',
  `ipv6_mode` enum('ALLOW_ALL','DENY_ALL','WHITELIST') NOT NULL DEFAULT 'ALLOW_ALL',
  `ip_scope` enum('ALL','PRIVATE_ONLY','PUBLIC_ONLY') NOT NULL COMMENT 'IP访问范围限制',
  `is_enabled` tinyint(1) NOT NULL COMMENT '1启用 0禁用',
  `remark` varchar(255) DEFAULT NULL COMMENT '备注',
  `created_user_id` bigint(20) NOT NULL COMMENT '创建者ID',
  `expire_time` datetime DEFAULT NULL COMMENT '失效时间',
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp() COMMENT '更新时间',
  PRIMARY KEY (`user_id`) USING BTREE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `user_ip_whitelist`
--

DROP TABLE IF EXISTS `user_ip_whitelist`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `user_ip_whitelist` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT COMMENT '记录ID',
  `user_id` bigint(20) NOT NULL COMMENT '用户ID',
  `ip_cidr` varchar(70) NOT NULL COMMENT '单个IP或CIDR（如 192.168.1.1 / 192.168.0.0/16 / 2001:db8::/32）',
  `ip_type` enum('IPv4','IPv6') NOT NULL COMMENT 'IP类型',
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp() COMMENT '修改时间',
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_user_ip` (`user_id`,`ip_cidr`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=69 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `user_record`
--

DROP TABLE IF EXISTS `user_record`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `user_record` (
  `id` int(11) NOT NULL,
  `uid` int(11) NOT NULL COMMENT '用户id',
  `rating` int(11) NOT NULL DEFAULT 1500 COMMENT ' 	Cf得分，未参加过默认为1500',
  `create_time` datetime NOT NULL,
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  PRIMARY KEY (`id`) USING BTREE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `user_role`
--

DROP TABLE IF EXISTS `user_role`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `user_role` (
  `id` bigint(20) unsigned NOT NULL AUTO_INCREMENT COMMENT '记录id',
  `uid` bigint(20) unsigned NOT NULL COMMENT '用户id',
  `role_id` bigint(20) unsigned NOT NULL COMMENT '角色id',
  `create_time` datetime NOT NULL COMMENT '创建时间',
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp() COMMENT '更新时间',
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_uid_role_id` (`uid`,`role_id`) USING BTREE,
  KEY `idx_uid` (`uid`) USING BTREE,
  KEY `idx_role_id` (`role_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=107 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `user_solved_problem`
--

DROP TABLE IF EXISTS `user_solved_problem`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `user_solved_problem` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `user_id` bigint(20) NOT NULL COMMENT '用户id',
  `problem_id` bigint(20) NOT NULL COMMENT '题目id',
  `submit_id` bigint(20) DEFAULT NULL COMMENT 'AC提交id',
  `is_solved` tinyint(1) DEFAULT 0 COMMENT '是否AC',
  `solved_time` datetime DEFAULT NULL COMMENT 'AC时间',
  `score` int(11) DEFAULT 0 COMMENT 'OI最高得分',
  `create_time` datetime NOT NULL,
  `update_time` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  PRIMARY KEY (`id`) USING BTREE,
  UNIQUE KEY `uk_user_id_problem_id` (`user_id`,`problem_id`) USING BTREE,
  UNIQUE KEY `idx_submit_id` (`submit_id`) USING BTREE,
  KEY `idx_user_id` (`user_id`) USING BTREE,
  KEY `idx_problem_id` (`problem_id`) USING BTREE
) ENGINE=InnoDB AUTO_INCREMENT=499478 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci ROW_FORMAT=DYNAMIC;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!40103 SET TIME_ZONE=@OLD_TIME_ZONE */;

/*!40101 SET SQL_MODE=@OLD_SQL_MODE */;
/*!40014 SET FOREIGN_KEY_CHECKS=@OLD_FOREIGN_KEY_CHECKS */;
/*!40014 SET UNIQUE_CHECKS=@OLD_UNIQUE_CHECKS */;
/*!40101 SET CHARACTER_SET_CLIENT=@OLD_CHARACTER_SET_CLIENT */;
/*!40101 SET CHARACTER_SET_RESULTS=@OLD_CHARACTER_SET_RESULTS */;
/*!40101 SET COLLATION_CONNECTION=@OLD_COLLATION_CONNECTION */;
/*!40111 SET SQL_NOTES=@OLD_SQL_NOTES */;

-- Dump completed on 2026-11-30 16:52:06
