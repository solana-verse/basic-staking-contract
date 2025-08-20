use anchor_lang::prelude::*;
use anchor_lang::system_program::{transfer, Transfer};

declare_id!("D8mmAzhwSdT9uwBULz5bhiLTWdaHtS7HhGvnT2BNV9ox");

const POINTS_PER_SOL_PER_DAY: u64 = 1_000_000; // Using micro-points for precision
const LAMPORTS_PER_SOL: u64 = 1_000_000_000;
const SECONDS_PER_DAY: u64 = 86_400;

#[program]
pub mod basic_staking_program {
    use super::*;

    pub fn initialize(ctx: Context<Initialize>) -> Result<()> {
        let stake_data = &mut ctx.accounts.stake_data;
        stake_data.staker = ctx.accounts.user.key();
        stake_data.amount = 0;
        stake_data.total_points = 0;
        stake_data.last_ts = Clock::get()?.unix_timestamp;
        stake_data.stake_bump = ctx.bumps.stake_data;
        stake_data.vault_bump = ctx.bumps.vault; // Store the vault's bump

        msg!(
            "Stake and Vault accounts initialized for user: {}",
            stake_data.staker
        );
        Ok(())
    }

    pub fn stake(ctx: Context<Stake>, amount: u64) -> Result<()> {
        let stake_data = &mut ctx.accounts.stake_data;

        // Always update points before changing the stake amount
        update_points(stake_data, Clock::get()?.unix_timestamp)?;

        // Transfer SOL from the user to the vault PDA
        let cpi_ctx = CpiContext::new(
            ctx.accounts.system_program.to_account_info(),
            Transfer {
                from: ctx.accounts.user.to_account_info(),
                to: ctx.accounts.vault.to_account_info(), // Transfer to vault
            },
        );
        transfer(cpi_ctx, amount)?;

        stake_data.amount = ctx.accounts.vault.lamports();

        msg!("Staked {} lamports.", amount);
        msg!("Total staked amount: {} lamports.", stake_data.amount);
        Ok(())
    }

    pub fn unstake(ctx: Context<Unstake>, amount: u64) -> Result<()> {
        let stake_data = &mut ctx.accounts.stake_data;

        // Update points before unstaking
        update_points(stake_data, Clock::get()?.unix_timestamp)?;

        require!(amount <= stake_data.amount, StakingError::NotEnoughSol);

        // Seeds for the vault PDA to sign the transfer
        let vault_seeds = &[
            b"vault",
            ctx.accounts.user.to_account_info().key.as_ref(),
            &[stake_data.vault_bump],
        ];
        let signer_seeds = &[&vault_seeds[..]];

        // Transfer SOL from the vault PDA back to the user
        let cpi_ctx = CpiContext::new(
            ctx.accounts.system_program.to_account_info(),
            Transfer {
                from: ctx.accounts.vault.to_account_info(), // Transfer from vault
                to: ctx.accounts.user.to_account_info(),
            },
        )
        .with_signer(signer_seeds);
        transfer(cpi_ctx, amount)?;

        stake_data.amount = ctx.accounts.vault.lamports();

        msg!("Unstaked {} lamports.", amount);
        msg!("Remaining staked amount: {} lamports.", stake_data.amount);
        Ok(())
    }

    pub fn check_points(ctx: Context<CheckPoints>) -> Result<()> {
        let stake_data = &mut ctx.accounts.stake_data;
        update_points(stake_data, Clock::get()?.unix_timestamp)?;
        msg!("User has {} micro-points.", stake_data.total_points);
        Ok(())
    }

    pub fn claim_points(ctx: Context<ClaimPoints>) -> Result<()> {
        let stake_data = &mut ctx.accounts.stake_data;
        update_points(stake_data, Clock::get()?.unix_timestamp)?;

        if stake_data.total_points == 0 {
            msg!("No points available to claim.");
            return Ok(());
        }

        msg!(
            "Claiming {} micro-points for user: {}",
            stake_data.total_points,
            stake_data.staker
        );
        stake_data.total_points = 0;
        msg!("Points claimed successfully.");
        Ok(())
    }
}

// Helper function to update points
fn update_points(stake_data: &mut Account<StakeData>, current_time: i64) -> Result<()> {
    let time_elapsed = current_time
        .checked_sub(stake_data.last_ts)
        .ok_or(StakingError::InvalidTimestamp)? as u64;

    if time_elapsed > 0 && stake_data.amount > 0 {
        let new_points = calculate_points_earned(stake_data.amount, time_elapsed)?;
        stake_data.total_points = stake_data
            .total_points
            .checked_add(new_points)
            .ok_or(StakingError::CalculationOverflow)?;
    }
    stake_data.last_ts = current_time;
    Ok(())
}

// Helper function to calculate points
fn calculate_points_earned(staked_amount: u64, time_elapsed_seconds: u64) -> Result<u64> {
    let points = (staked_amount as u128)
        .checked_mul(time_elapsed_seconds as u128)
        .and_then(|res| res.checked_mul(POINTS_PER_SOL_PER_DAY as u128))
        .and_then(|res| res.checked_div(LAMPORTS_PER_SOL as u128))
        .and_then(|res| res.checked_div(SECONDS_PER_DAY as u128))
        .ok_or(StakingError::CalculationOverflow)?;
    Ok(points as u64)
}

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(
        init,
        payer = user,
        space = 8 + StakeData::INIT_SPACE,
        seeds = [b"stake", user.key().as_ref()],
        bump
    )]
    pub stake_data: Account<'info, StakeData>,
    #[account(
        seeds = [b"vault", user.key().as_ref()],
        bump
    )]
    pub vault: SystemAccount<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct Stake<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(
        mut,
        seeds = [b"stake", user.key().as_ref()],
        bump = stake_data.stake_bump
    )]
    pub stake_data: Account<'info, StakeData>,
    #[account(
        mut,
        seeds = [b"vault", user.key().as_ref()],
        bump = stake_data.vault_bump
    )]
    pub vault: SystemAccount<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct Unstake<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(
        mut,
        seeds = [b"stake", user.key().as_ref()],
        bump = stake_data.stake_bump
    )]
    pub stake_data: Account<'info, StakeData>,
    #[account(
        mut,
        seeds = [b"vault", user.key().as_ref()],
        bump = stake_data.vault_bump
    )]
    pub vault: SystemAccount<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct CheckPoints<'info> {
    #[account(mut, seeds = [b"stake", user.key().as_ref()], bump = stake_data.stake_bump)]
    pub stake_data: Account<'info, StakeData>,
    pub user: Signer<'info>,
}

#[derive(Accounts)]
pub struct ClaimPoints<'info> {
    #[account(mut, seeds = [b"stake", user.key().as_ref()], bump = stake_data.stake_bump)]
    pub stake_data: Account<'info, StakeData>,
    pub user: Signer<'info>,
}

#[account]
#[derive(InitSpace)]
pub struct StakeData {
    pub staker: Pubkey,
    pub amount: u64,
    pub total_points: u64,
    pub last_ts: i64,
    pub stake_bump: u8,
    pub vault_bump: u8, // Bump for the vault PDA
}

#[error_code]
pub enum StakingError {
    #[msg("You have not staked this much SOL.")]
    NotEnoughSol,
    #[msg("Invalid timestamp for point calculation.")]
    InvalidTimestamp,
    #[msg("An arithmetic operation resulted in an overflow.")]
    CalculationOverflow,
}
